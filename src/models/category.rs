use serde::{Deserialize, Serialize};

/// Category used when a sound's category is removed or missing.
pub const FALLBACK_CATEGORY_ID: &str = "custom";

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Category {
    pub id: String,
    pub name: String,
}

impl Category {
    pub fn new(id: impl Into<String>, name: impl Into<String>) -> Self {
        Self {
            id: id.into(),
            name: name.into(),
        }
    }
}

/// Built-in categories created for a fresh configuration.
pub fn default_categories() -> Vec<Category> {
    vec![
        Category::new("meme", "Meme"),
        Category::new("gaming", "Gaming"),
        Category::new("horror", "Horror"),
        Category::new("anime", "Anime"),
        Category::new("music", "Music"),
        Category::new("custom", "Custom"),
    ]
}
