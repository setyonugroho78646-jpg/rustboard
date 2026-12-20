//
// RustBoard Virtual Audio - PortCls WaveRT kernel driver (original implementation)
//
// Design summary:
//   * CAdapter owns a 64 KB non-paged ring buffer shared between the render
//     and capture streams.
//   * Each WaveRT stream tracks how many bytes the "hardware" would have
//     consumed since it entered KSSTATE_RUN (QPC based, quantized to sample
//     blocks). A 1 ms high resolution timer pumps the newly consumed slice:
//     render copies from the client buffer into the ring, capture copies from
//     the ring back into the client buffer (silence on underrun).
//   * GetPositionRegister/GetClockRegister report not-implemented so the OS
//     falls back to GetPosition.
//

#define PUT_GUIDS_HERE
#include "rustboard.h"

// ---------------------------------------------------------------------------
// Kernel allocation operators (POOL_FLAGS-aware placement new).
// ---------------------------------------------------------------------------
void* __cdecl operator new(size_t Size, POOL_FLAGS Flags, ULONG Tag)
{
    return ExAllocatePool2(Flags, Size, Tag);
}

void __cdecl operator delete(void* Ptr)
{
    if (Ptr != NULL)
    {
        ExFreePoolWithTag(Ptr, RB_TAG);
    }
}

void __cdecl operator delete(void* Ptr, size_t)
{
    if (Ptr != NULL)
    {
        ExFreePoolWithTag(Ptr, RB_TAG);
    }
}

void __cdecl operator delete(void* Ptr, POOL_FLAGS, ULONG)
{
    if (Ptr != NULL)
    {
        ExFreePoolWithTag(Ptr, RB_TAG);
    }
}

// ---------------------------------------------------------------------------
// KS data ranges and filter descriptors.
// ---------------------------------------------------------------------------
static KSDATARANGE_AUDIO g_RbStreamRange =
{
    {
        sizeof(KSDATARANGE_AUDIO),
        0,
        0,
        0,
        STATICGUIDOF(KSDATAFORMAT_TYPE_AUDIO),
        STATICGUIDOF(KSDATAFORMAT_SUBTYPE_PCM),
        STATICGUIDOF(KSDATAFORMAT_SPECIFIER_WAVEFORMATEX)
    },
    RB_CHANNELS,
    RB_BITS,
    RB_BITS,
    RB_SAMPLE_RATE,
    RB_SAMPLE_RATE
};

static PKSDATARANGE g_RbStreamRangePtrs[] =
{
    reinterpret_cast<PKSDATARANGE>(&g_RbStreamRange)
};

static KSDATARANGE g_RbBridgeRange =
{
    sizeof(KSDATARANGE),
    0,
    0,
    0,
    STATICGUIDOF(KSDATAFORMAT_TYPE_AUDIO),
    STATICGUIDOF(KSDATAFORMAT_SUBTYPE_ANALOG),
    STATICGUIDOF(KSDATAFORMAT_SPECIFIER_NONE)
};

static PKSDATARANGE g_RbBridgeRangePtrs[] =
{
    &g_RbBridgeRange
};

static PCPIN_DESCRIPTOR g_RenderWavePins[] =
{
    // Pin 0: host render stream (client writes audio here).
    {
        1, 1, 0, NULL,
        {
            0, NULL, 0, NULL,
            SIZEOF_ARRAY(g_RbStreamRangePtrs), g_RbStreamRangePtrs,
            KSPIN_DATAFLOW_IN, KSPIN_COMMUNICATION_SINK,
            &KSCATEGORY_AUDIO, NULL, 0
        }
    },
    // Pin 1: bridge to the render topology.
    {
        0, 0, 0, NULL,
        {
            0, NULL, 0, NULL,
            SIZEOF_ARRAY(g_RbBridgeRangePtrs), g_RbBridgeRangePtrs,
            KSPIN_DATAFLOW_OUT, KSPIN_COMMUNICATION_NONE,
            &KSCATEGORY_AUDIO, NULL, 0
        }
    }
};

static PCCONNECTION_DESCRIPTOR g_RenderWaveConnections[] =
{
    { PCFILTER_NODE, RB_RENDER_PIN_HOST, PCFILTER_NODE, RB_RENDER_PIN_BRIDGE }
};

static PCPIN_DESCRIPTOR g_CaptureWavePins[] =
{
    // Pin 0: bridge from the capture topology.
    {
        0, 0, 0, NULL,
        {
            0, NULL, 0, NULL,
            SIZEOF_ARRAY(g_RbBridgeRangePtrs), g_RbBridgeRangePtrs,
            KSPIN_DATAFLOW_IN, KSPIN_COMMUNICATION_NONE,
            &KSCATEGORY_AUDIO, NULL, 0
        }
    },
    // Pin 1: host capture stream (client reads audio here).
    {
        1, 1, 0, NULL,
        {
            0, NULL, 0, NULL,
            SIZEOF_ARRAY(g_RbStreamRangePtrs), g_RbStreamRangePtrs,
            KSPIN_DATAFLOW_OUT, KSPIN_COMMUNICATION_SINK,
            &KSCATEGORY_AUDIO, NULL, 0
        }
    }
};

static PCCONNECTION_DESCRIPTOR g_CaptureWaveConnections[] =
{
    { PCFILTER_NODE, RB_CAPTURE_PIN_BRIDGE, PCFILTER_NODE, RB_CAPTURE_PIN_HOST }
};

static PCPIN_DESCRIPTOR g_RenderTopoPins[] =
{
    // Pin 0: input from the render wave filter.
    {
        0, 0, 0, NULL,
        {
            0, NULL, 0, NULL,
            SIZEOF_ARRAY(g_RbBridgeRangePtrs), g_RbBridgeRangePtrs,
            KSPIN_DATAFLOW_IN, KSPIN_COMMUNICATION_NONE,
            &KSCATEGORY_AUDIO, NULL, 0
        }
    },
    // Pin 1: physical speaker endpoint.
    {
        0, 0, 0, NULL,
        {
            0, NULL, 0, NULL,
            SIZEOF_ARRAY(g_RbBridgeRangePtrs), g_RbBridgeRangePtrs,
            KSPIN_DATAFLOW_OUT, KSPIN_COMMUNICATION_NONE,
            &KSNODETYPE_SPEAKER, NULL, 0
        }
    }
};

static PCCONNECTION_DESCRIPTOR g_RenderTopoConnections[] =
{
    { PCFILTER_NODE, RB_TOPO_PIN_IN, PCFILTER_NODE, RB_TOPO_PIN_OUT }
};

static PCPIN_DESCRIPTOR g_CaptureTopoPins[] =
{
    // Pin 0: physical microphone source.
    {
        0, 0, 0, NULL,
        {
            0, NULL, 0, NULL,
            SIZEOF_ARRAY(g_RbBridgeRangePtrs), g_RbBridgeRangePtrs,
            KSPIN_DATAFLOW_IN, KSPIN_COMMUNICATION_NONE,
            &KSNODETYPE_MICROPHONE, NULL, 0
        }
    },
    // Pin 1: output to the capture wave filter.
    {
        0, 0, 0, NULL,
        {
            0, NULL, 0, NULL,
            SIZEOF_ARRAY(g_RbBridgeRangePtrs), g_RbBridgeRangePtrs,
            KSPIN_DATAFLOW_OUT, KSPIN_COMMUNICATION_NONE,
            &KSCATEGORY_AUDIO, NULL, 0
        }
    }
};

static PCCONNECTION_DESCRIPTOR g_CaptureTopoConnections[] =
{
    { PCFILTER_NODE, RB_TOPO_PIN_IN, PCFILTER_NODE, RB_TOPO_PIN_OUT }
};

const PCFILTER_DESCRIPTOR g_RenderWaveDesc =
{
    0, NULL,
    sizeof(PCPIN_DESCRIPTOR), SIZEOF_ARRAY(g_RenderWavePins), g_RenderWavePins,
    sizeof(PCNODE_DESCRIPTOR), 0, NULL,
    SIZEOF_ARRAY(g_RenderWaveConnections), g_RenderWaveConnections,
    0, NULL
};

const PCFILTER_DESCRIPTOR g_CaptureWaveDesc =
{
    0, NULL,
    sizeof(PCPIN_DESCRIPTOR), SIZEOF_ARRAY(g_CaptureWavePins), g_CaptureWavePins,
    sizeof(PCNODE_DESCRIPTOR), 0, NULL,
    SIZEOF_ARRAY(g_CaptureWaveConnections), g_CaptureWaveConnections,
    0, NULL
};

const PCFILTER_DESCRIPTOR g_RenderTopoDesc =
{
    0, NULL,
    sizeof(PCPIN_DESCRIPTOR), SIZEOF_ARRAY(g_RenderTopoPins), g_RenderTopoPins,
    sizeof(PCNODE_DESCRIPTOR), 0, NULL,
    SIZEOF_ARRAY(g_RenderTopoConnections), g_RenderTopoConnections,
    0, NULL
};

const PCFILTER_DESCRIPTOR g_CaptureTopoDesc =
{
    0, NULL,
    sizeof(PCPIN_DESCRIPTOR), SIZEOF_ARRAY(g_CaptureTopoPins), g_CaptureTopoPins,
    sizeof(PCNODE_DESCRIPTOR), 0, NULL,
    SIZEOF_ARRAY(g_CaptureTopoConnections), g_CaptureTopoConnections,
    0, NULL
};

// ---------------------------------------------------------------------------
// CAdapter
// ---------------------------------------------------------------------------
CAdapter::CAdapter()
    : m_Ref(1),
      m_DeviceObject(NULL),
      m_RenderWave(NULL),
      m_RenderTopo(NULL),
      m_CaptureWave(NULL),
      m_CaptureTopo(NULL),
      m_PowerRegistered(FALSE),
      m_Ring(NULL),
      m_RingSize(RB_RING_BYTES),
      m_RingWritten(0),
      m_RingRead(0)
{
    KeInitializeSpinLock(&m_RingLock);
    m_Ring = static_cast<BYTE*>(ExAllocatePool2(POOL_FLAG_NON_PAGED, RB_RING_BYTES, RB_TAG));
    if (m_Ring != NULL)
    {
        RtlZeroMemory(m_Ring, RB_RING_BYTES);
    }
}

CAdapter::~CAdapter()
{
    ReleasePorts();
    if (m_Ring != NULL)
    {
        ExFreePoolWithTag(m_Ring, RB_TAG);
        m_Ring = NULL;
    }
}

STDMETHODIMP_(NTSTATUS) CAdapter::QueryInterface(REFIID Riid, PVOID* Out)
{
    if (Out == NULL)
    {
        return STATUS_INVALID_PARAMETER;
    }

    if (IsEqualGUIDAligned(Riid, IID_IUnknown) || IsEqualGUIDAligned(Riid, IID_IAdapterPowerManagement))
    {
        *Out = static_cast<IAdapterPowerManagement*>(this);
    }
    else if (IsEqualGUIDAligned(Riid, IID_IRustBoardLink))
    {
        *Out = static_cast<IRustBoardLink*>(this);
    }
    else
    {
        *Out = NULL;
        return STATUS_NOINTERFACE;
    }

    AddRef();
    return STATUS_SUCCESS;
}

STDMETHODIMP_(ULONG) CAdapter::AddRef()
{
    return static_cast<ULONG>(InterlockedIncrement(&m_Ref));
}

STDMETHODIMP_(ULONG) CAdapter::Release()
{
    LONG refs = InterlockedDecrement(&m_Ref);
    if (refs == 0)
    {
        delete this;
    }
    return static_cast<ULONG>(refs);
}

STDMETHODIMP_(void) CAdapter::PowerChangeState(POWER_STATE NewState)
{
    UNREFERENCED_PARAMETER(NewState);
}

STDMETHODIMP_(NTSTATUS) CAdapter::QueryPowerChangeState(POWER_STATE NewStateQuery)
{
    UNREFERENCED_PARAMETER(NewStateQuery);
    return STATUS_SUCCESS;
}

STDMETHODIMP_(NTSTATUS) CAdapter::QueryDeviceCapabilities(PDEVICE_CAPABILITIES PowerDeviceCaps)
{
    UNREFERENCED_PARAMETER(PowerDeviceCaps);
    return STATUS_SUCCESS;
}

void CAdapter::LoopbackWrite(_In_reads_bytes_(Bytes) const BYTE* Data, _In_ ULONG Bytes)
{
    if (m_Ring == NULL || Data == NULL || Bytes == 0)
    {
        return;
    }

    KIRQL oldIrql;
    KeAcquireSpinLock(&m_RingLock, &oldIrql);

    ULONG offset = static_cast<ULONG>(m_RingWritten % m_RingSize);
    ULONG copied = 0;
    while (copied < Bytes)
    {
        ULONG chunk = m_RingSize - offset;
        if (chunk > Bytes - copied)
        {
            chunk = Bytes - copied;
        }
        RtlCopyMemory(m_Ring + offset, Data + copied, chunk);
        copied += chunk;
        offset = 0;
    }

    m_RingWritten += Bytes;
    if (m_RingWritten - m_RingRead > m_RingSize)
    {
        m_RingRead = m_RingWritten - m_RingSize;
    }

    KeReleaseSpinLock(&m_RingLock, oldIrql);
}

void CAdapter::LoopbackRead(_Out_writes_bytes_(Bytes) BYTE* Data, _In_ ULONG Bytes)
{
    if (Data == NULL || Bytes == 0)
    {
        return;
    }

    if (m_Ring == NULL)
    {
        RtlZeroMemory(Data, Bytes);
        return;
    }

    ULONG available = 0;
    ULONG toCopy = 0;

    KIRQL oldIrql;
    KeAcquireSpinLock(&m_RingLock, &oldIrql);

    ULONGLONG avail64 = m_RingWritten - m_RingRead;
    available = (avail64 > Bytes) ? Bytes : static_cast<ULONG>(avail64);
    toCopy = available;

    ULONG offset = static_cast<ULONG>(m_RingRead % m_RingSize);
    ULONG copied = 0;
    while (copied < toCopy)
    {
        ULONG chunk = m_RingSize - offset;
        if (chunk > toCopy - copied)
        {
            chunk = toCopy - copied;
        }
        RtlCopyMemory(Data + copied, m_Ring + offset, chunk);
        copied += chunk;
        offset = 0;
    }
    m_RingRead += toCopy;

    KeReleaseSpinLock(&m_RingLock, oldIrql);

    if (toCopy < Bytes)
    {
        RtlZeroMemory(Data + toCopy, Bytes - toCopy);
    }
}

void CAdapter::LoopbackFlushRead()
{
    KIRQL oldIrql;
    KeAcquireSpinLock(&m_RingLock, &oldIrql);
    m_RingRead = m_RingWritten;
    KeReleaseSpinLock(&m_RingLock, oldIrql);
}

void CAdapter::ReleasePorts()
{
    if (m_RenderWave != NULL)
    {
        m_RenderWave->Release();
        m_RenderWave = NULL;
    }
    if (m_RenderTopo != NULL)
    {
        m_RenderTopo->Release();
        m_RenderTopo = NULL;
    }
    if (m_CaptureWave != NULL)
    {
        m_CaptureWave->Release();
        m_CaptureWave = NULL;
    }
    if (m_CaptureTopo != NULL)
    {
        m_CaptureTopo->Release();
        m_CaptureTopo = NULL;
    }
}

NTSTATUS CAdapter::InstallWave(_In_ BOOLEAN Capture, _In_ PDEVICE_OBJECT DeviceObject, _In_ PIRP Irp,
                               _In_ PRESOURCELIST ResourceList, _Out_ PUNKNOWN* OutPort)
{
    *OutPort = NULL;

    CMiniportWaveRT* mini = new (POOL_FLAG_NON_PAGED, RB_TAG) CMiniportWaveRT(Capture);
    if (mini == NULL)
    {
        return STATUS_INSUFFICIENT_RESOURCES;
    }

    PPORT port = NULL;
    NTSTATUS status = PcNewPort(&port, CLSID_PortWaveRT);
    if (!NT_SUCCESS(status))
    {
        mini->Release();
        return status;
    }

    PUNKNOWN portUnknown = static_cast<PUNKNOWN>(static_cast<IPort*>(port));
    PUNKNOWN miniUnknown = static_cast<PUNKNOWN>(static_cast<IMiniportWaveRT*>(mini));
    PUNKNOWN adapterUnknown = static_cast<PUNKNOWN>(static_cast<IAdapterPowerManagement*>(this));

    status = port->Init(DeviceObject, Irp, miniUnknown, adapterUnknown, ResourceList);
    if (NT_SUCCESS(status))
    {
        status = PcRegisterSubdevice(DeviceObject, const_cast<PWSTR>(Capture ? RB_NAME_CAPTURE : RB_NAME_RENDER), portUnknown);
    }

    mini->Release();

    if (NT_SUCCESS(status))
    {
        *OutPort = portUnknown;
    }
    else
    {
        portUnknown->Release();
    }
    return status;
}

NTSTATUS CAdapter::InstallTopology(_In_ BOOLEAN Capture, _In_ PDEVICE_OBJECT DeviceObject, _In_ PIRP Irp,
                                   _In_ PRESOURCELIST ResourceList, _Out_ PUNKNOWN* OutPort)
{
    *OutPort = NULL;

    CMiniportTopology* mini = new (POOL_FLAG_NON_PAGED, RB_TAG) CMiniportTopology(Capture);
    if (mini == NULL)
    {
        return STATUS_INSUFFICIENT_RESOURCES;
    }

    PPORT port = NULL;
    NTSTATUS status = PcNewPort(&port, CLSID_PortTopology);
    if (!NT_SUCCESS(status))
    {
        mini->Release();
        return status;
    }

    PUNKNOWN portUnknown = static_cast<PUNKNOWN>(static_cast<IPort*>(port));
    PUNKNOWN miniUnknown = static_cast<PUNKNOWN>(static_cast<IMiniportTopology*>(mini));
    PUNKNOWN adapterUnknown = static_cast<PUNKNOWN>(static_cast<IAdapterPowerManagement*>(this));

    status = port->Init(DeviceObject, Irp, miniUnknown, adapterUnknown, ResourceList);
    if (NT_SUCCESS(status))
    {
        status = PcRegisterSubdevice(DeviceObject, const_cast<PWSTR>(Capture ? RB_NAME_TOPO_CAPTURE : RB_NAME_TOPO_RENDER), portUnknown);
    }

    mini->Release();

    if (NT_SUCCESS(status))
    {
        *OutPort = portUnknown;
    }
    else
    {
        portUnknown->Release();
    }
    return status;
}

NTSTATUS CAdapter::Start(_In_ PDEVICE_OBJECT DeviceObject, _In_ PIRP Irp, _In_ PRESOURCELIST ResourceList)
{
    m_DeviceObject = DeviceObject;

    if (m_Ring == NULL)
    {
        return STATUS_INSUFFICIENT_RESOURCES;
    }

    NTSTATUS status = PcRegisterAdapterPowerManagement(
        static_cast<PUNKNOWN>(static_cast<IAdapterPowerManagement*>(this)), DeviceObject);
    if (!NT_SUCCESS(status))
    {
        return status;
    }
    m_PowerRegistered = TRUE;

    status = InstallWave(FALSE, DeviceObject, Irp, ResourceList, &m_RenderWave);
    if (NT_SUCCESS(status))
    {
        status = InstallTopology(FALSE, DeviceObject, Irp, ResourceList, &m_RenderTopo);
    }
    if (NT_SUCCESS(status))
    {
        status = InstallWave(TRUE, DeviceObject, Irp, ResourceList, &m_CaptureWave);
    }
    if (NT_SUCCESS(status))
    {
        status = InstallTopology(TRUE, DeviceObject, Irp, ResourceList, &m_CaptureTopo);
    }

    // Wave render output bridge -> render topology input.
    if (NT_SUCCESS(status))
    {
        status = PcRegisterPhysicalConnection(
            DeviceObject, m_RenderWave, RB_RENDER_PIN_BRIDGE, m_RenderTopo, RB_TOPO_PIN_IN);
    }
    // Capture topology output -> wave capture input bridge.
    if (NT_SUCCESS(status))
    {
        status = PcRegisterPhysicalConnection(
            DeviceObject, m_CaptureTopo, RB_TOPO_PIN_OUT, m_CaptureWave, RB_CAPTURE_PIN_BRIDGE);
    }

    ReleasePorts();

    if (!NT_SUCCESS(status) && m_PowerRegistered)
    {
        PcUnregisterAdapterPowerManagement(DeviceObject);
        m_PowerRegistered = FALSE;
    }
    return status;
}

// ---------------------------------------------------------------------------
// CMiniportWaveRT
// ---------------------------------------------------------------------------
CMiniportWaveRT::CMiniportWaveRT(_In_ BOOLEAN Capture)
    : m_Ref(1),
      m_Capture(Capture),
      m_Link(NULL),
      m_Desc(Capture ? &g_CaptureWaveDesc : &g_RenderWaveDesc)
{
}

CMiniportWaveRT::~CMiniportWaveRT()
{
    if (m_Link != NULL)
    {
        m_Link->Release();
        m_Link = NULL;
    }
}

STDMETHODIMP_(NTSTATUS) CMiniportWaveRT::QueryInterface(REFIID Riid, PVOID* Out)
{
    if (Out == NULL)
    {
        return STATUS_INVALID_PARAMETER;
    }

    if (IsEqualGUIDAligned(Riid, IID_IUnknown) ||
        IsEqualGUIDAligned(Riid, IID_IMiniport) ||
        IsEqualGUIDAligned(Riid, IID_IMiniportWaveRT))
    {
        *Out = static_cast<IMiniportWaveRT*>(this);
    }
    else
    {
        *Out = NULL;
        return STATUS_NOINTERFACE;
    }

    AddRef();
    return STATUS_SUCCESS;
}

STDMETHODIMP_(ULONG) CMiniportWaveRT::AddRef()
{
    return static_cast<ULONG>(InterlockedIncrement(&m_Ref));
}

STDMETHODIMP_(ULONG) CMiniportWaveRT::Release()
{
    LONG refs = InterlockedDecrement(&m_Ref);
    if (refs == 0)
    {
        delete this;
    }
    return static_cast<ULONG>(refs);
}

STDMETHODIMP_(NTSTATUS) CMiniportWaveRT::GetDescription(_Out_ PPCFILTER_DESCRIPTOR* Description)
{
    if (Description == NULL)
    {
        return STATUS_INVALID_PARAMETER;
    }
    *Description = const_cast<PCFILTER_DESCRIPTOR*>(m_Desc);
    return STATUS_SUCCESS;
}

STDMETHODIMP_(NTSTATUS) CMiniportWaveRT::DataRangeIntersection(
    _In_ ULONG PinId, _In_ PKSDATARANGE DataRange, _In_ PKSDATARANGE MatchingDataRange,
    _In_ ULONG OutputBufferLength, _Out_writes_bytes_to_opt_(OutputBufferLength, *ResultantFormatLength) PVOID ResultantFormat,
    _Out_ PULONG ResultantFormatLength)
{
    UNREFERENCED_PARAMETER(PinId);
    UNREFERENCED_PARAMETER(ResultantFormat);

    if (DataRange == NULL || MatchingDataRange == NULL || ResultantFormatLength == NULL)
    {
        return STATUS_INVALID_PARAMETER;
    }

    if (!IsEqualGUIDAligned(DataRange->Specifier, KSDATAFORMAT_SPECIFIER_WAVEFORMATEX))
    {
        return STATUS_NOT_IMPLEMENTED;
    }

    const ULONG requiredSize = sizeof(KSDATAFORMAT_WAVEFORMATEX);

    if (OutputBufferLength == 0)
    {
        *ResultantFormatLength = requiredSize;
        return STATUS_BUFFER_OVERFLOW;
    }
    if (OutputBufferLength < requiredSize)
    {
        return STATUS_BUFFER_TOO_SMALL;
    }

    const KSDATARANGE_AUDIO* mine = reinterpret_cast<const KSDATARANGE_AUDIO*>(MatchingDataRange);
    const KSDATARANGE_AUDIO* client = reinterpret_cast<const KSDATARANGE_AUDIO*>(DataRange);
    if (mine->MaximumChannels != client->MaximumChannels)
    {
        return STATUS_NO_MATCH;
    }

    // Let the PortCls class handler build the resultant WAVEFORMATEX.
    return STATUS_NOT_IMPLEMENTED;
}

STDMETHODIMP_(NTSTATUS) CMiniportWaveRT::Init(
    _In_ PUNKNOWN UnknownAdapter, _In_ PRESOURCELIST ResourceList, _In_ PPORTWAVERT Port)
{
    UNREFERENCED_PARAMETER(ResourceList);
    UNREFERENCED_PARAMETER(Port);

    if (UnknownAdapter == NULL)
    {
        return STATUS_INVALID_PARAMETER;
    }
    if (m_Link != NULL)
    {
        return STATUS_SUCCESS;
    }
    return UnknownAdapter->QueryInterface(IID_IRustBoardLink, reinterpret_cast<PVOID*>(&m_Link));
}

STDMETHODIMP_(NTSTATUS) CMiniportWaveRT::NewStream(
    _Out_ PMINIPORTWAVERTSTREAM* Stream, _In_ PPORTWAVERTSTREAM PortStream,
    _In_ ULONG Pin, _In_ BOOLEAN Capture, _In_ PKSDATAFORMAT DataFormat)
{
    if (Stream == NULL || DataFormat == NULL)
    {
        return STATUS_INVALID_PARAMETER;
    }
    *Stream = NULL;

    const ULONG hostPin = m_Capture ? RB_CAPTURE_PIN_HOST : RB_RENDER_PIN_HOST;
    if (Capture != m_Capture || Pin != hostPin)
    {
        return STATUS_INVALID_PARAMETER;
    }
    if (!RbIsSupportedFormat(DataFormat))
    {
        return STATUS_INVALID_PARAMETER;
    }
    if (m_Link == NULL)
    {
        return STATUS_INVALID_DEVICE_STATE;
    }

    CMiniportWaveRTStream* stream = new (POOL_FLAG_NON_PAGED, RB_TAG)
        CMiniportWaveRTStream(m_Link, PortStream, Capture, DataFormat);
    if (stream == NULL)
    {
        return STATUS_INSUFFICIENT_RESOURCES;
    }
    if (!stream->IsValid())
    {
        stream->Release();
        return STATUS_INSUFFICIENT_RESOURCES;
    }

    *Stream = stream;
    return STATUS_SUCCESS;
}

STDMETHODIMP_(NTSTATUS) CMiniportWaveRT::GetDeviceDescription(_Out_ PDEVICE_DESCRIPTION DeviceDescription)
{
    if (DeviceDescription == NULL)
    {
        return STATUS_INVALID_PARAMETER;
    }

    RtlZeroMemory(DeviceDescription, sizeof(DEVICE_DESCRIPTION));
    DeviceDescription->Master = TRUE;
    DeviceDescription->ScatterGather = TRUE;
    DeviceDescription->Dma32BitAddresses = TRUE;
    DeviceDescription->InterfaceType = PCIBus;
    DeviceDescription->MaximumLength = 0xFFFFFFFF;
    return STATUS_SUCCESS;
}

// ---------------------------------------------------------------------------
// CMiniportWaveRTStream
// ---------------------------------------------------------------------------
CMiniportWaveRTStream::CMiniportWaveRTStream(
    _In_ IRustBoardLink* Link, _In_ PPORTWAVERTSTREAM PortStream,
    _In_ BOOLEAN Capture, _In_ PKSDATAFORMAT Format)
    : m_Ref(1),
      m_Link(Link),
      m_PortStream(PortStream),
      m_Capture(Capture),
      m_QpcFreq(1),
      m_State(KSSTATE_STOP),
      m_Mdl(NULL),
      m_Buffer(NULL),
      m_BufferSize(0),
      m_Timer(NULL),
      m_BaseBytes(0),
      m_AnchorQpc(0),
      m_PumpedBytes(0)
{
    UNREFERENCED_PARAMETER(Format);

    KeInitializeSpinLock(&m_Lock);

    if (m_Link != NULL)
    {
        m_Link->AddRef();
    }

    LARGE_INTEGER freq;
    LARGE_INTEGER now = KeQueryPerformanceCounter(&freq);
    if (freq.QuadPart > 0)
    {
        m_QpcFreq = static_cast<ULONGLONG>(freq.QuadPart);
    }
    m_AnchorQpc = static_cast<ULONGLONG>(now.QuadPart);

    m_Timer = ExAllocateTimer(TimerCallback, this, EX_TIMER_HIGH_RESOLUTION);
}

CMiniportWaveRTStream::~CMiniportWaveRTStream()
{
    if (m_Timer != NULL)
    {
        ExDeleteTimer(m_Timer, TRUE, TRUE, NULL);
        m_Timer = NULL;
    }
    if (m_Mdl != NULL && m_Buffer != NULL && m_PortStream != NULL)
    {
        m_PortStream->UnmapAllocatedPages(m_Buffer, m_Mdl);
        m_PortStream->FreePagesFromMdl(m_Mdl);
        m_Mdl = NULL;
        m_Buffer = NULL;
    }
    if (m_Link != NULL)
    {
        m_Link->Release();
        m_Link = NULL;
    }
}

STDMETHODIMP_(NTSTATUS) CMiniportWaveRTStream::QueryInterface(REFIID Riid, PVOID* Out)
{
    if (Out == NULL)
    {
        return STATUS_INVALID_PARAMETER;
    }

    if (IsEqualGUIDAligned(Riid, IID_IUnknown) ||
        IsEqualGUIDAligned(Riid, IID_IMiniportWaveRTStream))
    {
        *Out = static_cast<IMiniportWaveRTStream*>(this);
    }
    else
    {
        *Out = NULL;
        return STATUS_NOINTERFACE;
    }

    AddRef();
    return STATUS_SUCCESS;
}

STDMETHODIMP_(ULONG) CMiniportWaveRTStream::AddRef()
{
    return static_cast<ULONG>(InterlockedIncrement(&m_Ref));
}

STDMETHODIMP_(ULONG) CMiniportWaveRTStream::Release()
{
    LONG refs = InterlockedDecrement(&m_Ref);
    if (refs == 0)
    {
        delete this;
    }
    return static_cast<ULONG>(refs);
}

STDMETHODIMP_(NTSTATUS) CMiniportWaveRTStream::SetFormat(_In_ PKSDATAFORMAT DataFormat)
{
    // The format is fixed at stream creation; it cannot be changed.
    return RbIsSupportedFormat(DataFormat) ? STATUS_SUCCESS : STATUS_INVALID_PARAMETER;
}

ULONGLONG CMiniportWaveRTStream::TotalBytesAt(_In_ ULONGLONG NowQpc) const
{
    if (m_State != KSSTATE_RUN)
    {
        return m_BaseBytes;
    }

    ULONGLONG elapsed = NowQpc - m_AnchorQpc;
    ULONGLONG blocks = (elapsed / m_QpcFreq) * RB_BLOCKS_PER_SEC +
                       ((elapsed % m_QpcFreq) * RB_BLOCKS_PER_SEC) / m_QpcFreq;
    return m_BaseBytes + blocks * RB_BLOCK_ALIGN;
}

void CMiniportWaveRTStream::PumpLocked(_In_ ULONGLONG NowQpc)
{
    ULONGLONG target = TotalBytesAt(NowQpc);
    if (target <= m_PumpedBytes)
    {
        return;
    }

    if (m_Buffer == NULL || m_BufferSize < RB_BLOCK_ALIGN || m_Link == NULL)
    {
        m_PumpedBytes = target;
        return;
    }

    ULONGLONG remaining = target - m_PumpedBytes;
    ULONG offset = static_cast<ULONG>(m_PumpedBytes % m_BufferSize);

    if (m_Capture)
    {
        while (remaining > 0)
        {
            ULONG chunk = m_BufferSize - offset;
            if (static_cast<ULONGLONG>(chunk) > remaining)
            {
                chunk = static_cast<ULONG>(remaining);
            }
            m_Link->LoopbackRead(m_Buffer + offset, chunk);
            remaining -= chunk;
            offset += chunk;
            if (offset >= m_BufferSize)
            {
                offset = 0;
            }
        }
    }
    else
    {
        if (remaining > m_BufferSize)
        {
            // Only the most recent buffer-full of rendered audio is still available.
            remaining = m_BufferSize;
            offset = static_cast<ULONG>((target - remaining) % m_BufferSize);
        }
        while (remaining > 0)
        {
            ULONG chunk = m_BufferSize - offset;
            if (static_cast<ULONGLONG>(chunk) > remaining)
            {
                chunk = static_cast<ULONG>(remaining);
            }
            m_Link->LoopbackWrite(m_Buffer + offset, chunk);
            remaining -= chunk;
            offset += chunk;
            if (offset >= m_BufferSize)
            {
                offset = 0;
            }
        }
    }

    m_PumpedBytes = target;
}

VOID CMiniportWaveRTStream::TimerCallback(_In_ PEX_TIMER Timer, _In_opt_ PVOID Context)
{
    UNREFERENCED_PARAMETER(Timer);
    static_cast<CMiniportWaveRTStream*>(Context)->OnTimer();
}

void CMiniportWaveRTStream::OnTimer()
{
    LARGE_INTEGER now = KeQueryPerformanceCounter(NULL);

    KIRQL oldIrql;
    KeAcquireSpinLock(&m_Lock, &oldIrql);
    if (m_State == KSSTATE_RUN)
    {
        PumpLocked(static_cast<ULONGLONG>(now.QuadPart));
    }
    KeReleaseSpinLock(&m_Lock, oldIrql);
}

STDMETHODIMP_(NTSTATUS) CMiniportWaveRTStream::SetState(_In_ KSSTATE State)
{
    LARGE_INTEGER now = KeQueryPerformanceCounter(NULL);
    ULONGLONG nowQpc = static_cast<ULONGLONG>(now.QuadPart);

    KIRQL oldIrql;
    KeAcquireSpinLock(&m_Lock, &oldIrql);

    if (State == KSSTATE_RUN)
    {
        if (m_State != KSSTATE_RUN)
        {
            if (m_Timer == NULL)
            {
                KeReleaseSpinLock(&m_Lock, oldIrql);
                return STATUS_INSUFFICIENT_RESOURCES;
            }
            if (m_Capture && m_Link != NULL && m_State != KSSTATE_PAUSE)
            {
                // Start capturing live audio instead of stale ring contents.
                m_Link->LoopbackFlushRead();
            }
            m_PumpedBytes = m_BaseBytes;
            m_AnchorQpc = nowQpc;
            m_State = KSSTATE_RUN;
            ExSetTimer(m_Timer, -RB_TIMER_PERIOD_100NS, RB_TIMER_PERIOD_100NS, NULL);
        }
    }
    else
    {
        if (m_State == KSSTATE_RUN)
        {
            ULONGLONG target = TotalBytesAt(nowQpc);
            PumpLocked(nowQpc);
            m_BaseBytes = target;
            m_PumpedBytes = target;
            if (m_Timer != NULL)
            {
                ExCancelTimer(m_Timer, NULL);
            }
        }
        if (State == KSSTATE_STOP)
        {
            m_BaseBytes = 0;
            m_PumpedBytes = 0;
            m_AnchorQpc = nowQpc;
        }
        m_State = State;
    }

    KeReleaseSpinLock(&m_Lock, oldIrql);
    return STATUS_SUCCESS;
}

STDMETHODIMP_(NTSTATUS) CMiniportWaveRTStream::GetPosition(_Out_ PKSAUDIO_POSITION Position)
{
    if (Position == NULL)
    {
        return STATUS_INVALID_PARAMETER;
    }

    LARGE_INTEGER now = KeQueryPerformanceCounter(NULL);

    KIRQL oldIrql;
    KeAcquireSpinLock(&m_Lock, &oldIrql);
    ULONGLONG pos = TotalBytesAt(static_cast<ULONGLONG>(now.QuadPart));
    ULONG size = m_BufferSize;
    KeReleaseSpinLock(&m_Lock, oldIrql);

    ULONG offset = (size != 0) ? static_cast<ULONG>(pos % size) : 0;
    Position->PlayOffset = offset;
    Position->WriteOffset = offset;
    return STATUS_SUCCESS;
}

STDMETHODIMP_(NTSTATUS) CMiniportWaveRTStream::AllocateAudioBuffer(
    _In_ ULONG RequestedSize, _Out_ PMDL* AudioBufferMdl, _Out_ ULONG* ActualSize,
    _Out_ ULONG* OffsetFromFirstPage, _Out_ MEMORY_CACHING_TYPE* CacheType)
{
    if (AudioBufferMdl == NULL || ActualSize == NULL || OffsetFromFirstPage == NULL || CacheType == NULL)
    {
        return STATUS_INVALID_PARAMETER;
    }

    *AudioBufferMdl = NULL;
    *ActualSize = 0;
    *OffsetFromFirstPage = 0;
    *CacheType = MmCached;

    if (RequestedSize < RB_BLOCK_ALIGN || m_PortStream == NULL)
    {
        return STATUS_UNSUCCESSFUL;
    }

    RequestedSize -= RequestedSize % RB_BLOCK_ALIGN;

    PHYSICAL_ADDRESS highAddress;
    highAddress.HighPart = 0;
    highAddress.LowPart = MAXULONG;

    PMDL mdl = m_PortStream->AllocatePagesForMdl(highAddress, RequestedSize);
    if (mdl == NULL)
    {
        return STATUS_INSUFFICIENT_RESOURCES;
    }

    BYTE* buffer = static_cast<BYTE*>(m_PortStream->MapAllocatedPages(mdl, MmCached));
    if (buffer == NULL)
    {
        m_PortStream->FreePagesFromMdl(mdl);
        return STATUS_INSUFFICIENT_RESOURCES;
    }

    // Never expose stale kernel pool contents to user mode.
    RtlZeroMemory(buffer, RequestedSize);

    KIRQL oldIrql;
    KeAcquireSpinLock(&m_Lock, &oldIrql);
    PMDL oldMdl = m_Mdl;
    BYTE* oldBuffer = m_Buffer;
    m_Mdl = mdl;
    m_Buffer = buffer;
    m_BufferSize = RequestedSize;
    KeReleaseSpinLock(&m_Lock, oldIrql);

    if (oldMdl != NULL && oldBuffer != NULL)
    {
        m_PortStream->UnmapAllocatedPages(oldBuffer, oldMdl);
        m_PortStream->FreePagesFromMdl(oldMdl);
    }

    *AudioBufferMdl = mdl;
    *ActualSize = RequestedSize;
    *OffsetFromFirstPage = 0;
    *CacheType = MmCached;
    return STATUS_SUCCESS;
}

STDMETHODIMP_(VOID) CMiniportWaveRTStream::FreeAudioBuffer(_In_opt_ PMDL AudioBufferMdl, _In_ ULONG BufferSize)
{
    UNREFERENCED_PARAMETER(BufferSize);

    if (AudioBufferMdl == NULL)
    {
        return;
    }

    KIRQL oldIrql;
    BYTE* buffer = NULL;
    KeAcquireSpinLock(&m_Lock, &oldIrql);
    if (m_Mdl == AudioBufferMdl)
    {
        buffer = m_Buffer;
        m_Mdl = NULL;
        m_Buffer = NULL;
        m_BufferSize = 0;
    }
    KeReleaseSpinLock(&m_Lock, oldIrql);

    if (buffer != NULL && m_PortStream != NULL)
    {
        m_PortStream->UnmapAllocatedPages(buffer, AudioBufferMdl);
        m_PortStream->FreePagesFromMdl(AudioBufferMdl);
    }
}

STDMETHODIMP_(VOID) CMiniportWaveRTStream::GetHWLatency(_Out_ KSRTAUDIO_HWLATENCY* hwLatency)
{
    if (hwLatency == NULL)
    {
        return;
    }
    hwLatency->ChipsetDelay = 0;
    hwLatency->CodecDelay = 0;
    hwLatency->FifoSize = 0;
}

STDMETHODIMP_(NTSTATUS) CMiniportWaveRTStream::GetPositionRegister(_Out_ KSRTAUDIO_HWREGISTER* Register)
{
    UNREFERENCED_PARAMETER(Register);
    return STATUS_NOT_IMPLEMENTED;
}

STDMETHODIMP_(NTSTATUS) CMiniportWaveRTStream::GetClockRegister(_Out_ KSRTAUDIO_HWREGISTER* Register)
{
    UNREFERENCED_PARAMETER(Register);
    return STATUS_NOT_IMPLEMENTED;
}

// ---------------------------------------------------------------------------
// CMiniportTopology
// ---------------------------------------------------------------------------
CMiniportTopology::CMiniportTopology(_In_ BOOLEAN Capture)
    : m_Ref(1),
      m_Desc(Capture ? &g_CaptureTopoDesc : &g_RenderTopoDesc)
{
}

CMiniportTopology::~CMiniportTopology()
{
}

STDMETHODIMP_(NTSTATUS) CMiniportTopology::QueryInterface(REFIID Riid, PVOID* Out)
{
    if (Out == NULL)
    {
        return STATUS_INVALID_PARAMETER;
    }

    if (IsEqualGUIDAligned(Riid, IID_IUnknown) ||
        IsEqualGUIDAligned(Riid, IID_IMiniport) ||
        IsEqualGUIDAligned(Riid, IID_IMiniportTopology))
    {
        *Out = static_cast<IMiniportTopology*>(this);
    }
    else
    {
        *Out = NULL;
        return STATUS_NOINTERFACE;
    }

    AddRef();
    return STATUS_SUCCESS;
}

STDMETHODIMP_(ULONG) CMiniportTopology::AddRef()
{
    return static_cast<ULONG>(InterlockedIncrement(&m_Ref));
}

STDMETHODIMP_(ULONG) CMiniportTopology::Release()
{
    LONG refs = InterlockedDecrement(&m_Ref);
    if (refs == 0)
    {
        delete this;
    }
    return static_cast<ULONG>(refs);
}

STDMETHODIMP_(NTSTATUS) CMiniportTopology::GetDescription(_Out_ PPCFILTER_DESCRIPTOR* Description)
{
    if (Description == NULL)
    {
        return STATUS_INVALID_PARAMETER;
    }
    *Description = const_cast<PCFILTER_DESCRIPTOR*>(m_Desc);
    return STATUS_SUCCESS;
}

STDMETHODIMP_(NTSTATUS) CMiniportTopology::DataRangeIntersection(
    _In_ ULONG PinId, _In_ PKSDATARANGE DataRange, _In_ PKSDATARANGE MatchingDataRange,
    _In_ ULONG OutputBufferLength, _Out_writes_bytes_to_opt_(OutputBufferLength, *ResultantFormatLength) PVOID ResultantFormat,
    _Out_ PULONG ResultantFormatLength)
{
    UNREFERENCED_PARAMETER(PinId);
    UNREFERENCED_PARAMETER(DataRange);
    UNREFERENCED_PARAMETER(MatchingDataRange);
    UNREFERENCED_PARAMETER(OutputBufferLength);
    UNREFERENCED_PARAMETER(ResultantFormat);
    UNREFERENCED_PARAMETER(ResultantFormatLength);
    return STATUS_NOT_IMPLEMENTED;
}

STDMETHODIMP_(NTSTATUS) CMiniportTopology::Init(
    _In_ PUNKNOWN UnknownAdapter, _In_ PRESOURCELIST ResourceList, _In_ PPORTTOPOLOGY Port)
{
    UNREFERENCED_PARAMETER(UnknownAdapter);
    UNREFERENCED_PARAMETER(ResourceList);
    UNREFERENCED_PARAMETER(Port);
    return STATUS_SUCCESS;
}

// ---------------------------------------------------------------------------
// Driver entry points.
// ---------------------------------------------------------------------------
static PDRIVER_UNLOAD g_PcUnload = NULL;

static VOID RustBoardUnload(_In_ PDRIVER_OBJECT DriverObject)
{
    if (g_PcUnload != NULL)
    {
        g_PcUnload(DriverObject);
    }
}

static NTSTATUS StartDevice(_In_ PDEVICE_OBJECT DeviceObject, _In_ PIRP Irp, _In_ PRESOURCELIST ResourceList);

static NTSTATUS AddDevice(_In_ PDRIVER_OBJECT DriverObject, _In_ PDEVICE_OBJECT PhysicalDeviceObject)
{
    return PcAddAdapterDevice(DriverObject, PhysicalDeviceObject, StartDevice, RB_MAX_SUBDEVICES, 0);
}

static NTSTATUS StartDevice(_In_ PDEVICE_OBJECT DeviceObject, _In_ PIRP Irp, _In_ PRESOURCELIST ResourceList)
{
    CAdapter* adapter = new (POOL_FLAG_NON_PAGED, RB_TAG) CAdapter();
    if (adapter == NULL)
    {
        return STATUS_INSUFFICIENT_RESOURCES;
    }

    NTSTATUS status = adapter->Start(DeviceObject, Irp, ResourceList);
    adapter->Release();
    return status;
}

extern "C" NTSTATUS DriverEntry(_In_ PDRIVER_OBJECT DriverObject, _In_ PUNICODE_STRING RegistryPath)
{
    NTSTATUS status = PcInitializeAdapterDriver(DriverObject, RegistryPath, AddDevice);
    if (!NT_SUCCESS(status))
    {
        return status;
    }

    g_PcUnload = DriverObject->DriverUnload;
    DriverObject->DriverUnload = RustBoardUnload;
    return STATUS_SUCCESS;
}
