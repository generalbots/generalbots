use super::*;

fn de_nullable_field<'de, D, T>(deserializer: D) -> Result<Option<Option<T>>, D::Error>
where
    D: serde::Deserializer<'de>,
    T: serde::Deserialize<'de>,
{
    Option::<T>::deserialize(deserializer).map(Some)
}

#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct UpdatePriceListRequest {
    #[serde(default)]
    pub name: Option<String>,
    #[serde(default, deserialize_with = "de_nullable_field")]
    pub description: Option<Option<String>>,
    #[serde(default)]
    pub currency: Option<String>,
    #[serde(default)]
    pub discount_percent: Option<f64>,
    #[serde(default, deserialize_with = "de_nullable_field")]
    pub customer_group: Option<Option<String>>,
    #[serde(default, deserialize_with = "de_nullable_field")]
    pub valid_from: Option<Option<String>>,
    #[serde(default, deserialize_with = "de_nullable_field")]
    pub valid_until: Option<Option<String>>,
    #[serde(default)]
    pub is_default: Option<bool>,
    #[serde(default)]
    pub is_active: Option<bool>,
}

#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct CreatePriceListItemRequest {
    pub product_id: Option<Uuid>,
    pub service_id: Option<Uuid>,
    pub price: f64,
    #[serde(default = "default_min_quantity")]
    pub min_quantity: i32,
}

fn default_min_quantity() -> i32 {
    1
}

#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct UpdateCategoryRequest {
    #[serde(default)]
    pub name: Option<String>,
    #[serde(default, deserialize_with = "de_nullable_field")]
    pub description: Option<Option<String>>,
    #[serde(default, deserialize_with = "de_nullable_field")]
    pub image_url: Option<Option<String>>,
    #[serde(default)]
    pub sort_order: Option<i32>,
    #[serde(default)]
    pub is_active: Option<bool>,
}

#[derive(Debug, Serialize)]
pub struct ProductStats {
    pub total_products: i64,
    pub active_products: i64,
    pub total_services: i64,
    pub active_services: i64,
    pub low_stock_count: i64,
    pub total_stock_value: f64,
    pub categories_count: i64,
    pub price_lists_count: i64,
}

#[derive(Debug, Serialize)]
pub struct ProductWithVariants {
    pub product: Product,
    pub variants: Vec<ProductVariant>,
}
