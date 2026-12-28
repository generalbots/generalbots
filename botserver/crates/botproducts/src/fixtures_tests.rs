//! Offline fixture and scope checks for the Products MVP fixture (#4769).

use super::*;
use crate::fixtures::{sample_catalog_fixture, scoped_id, scoped_sample_catalog};
use std::collections::HashSet;

#[test]
fn fixture_covers_catalog_categories_services_and_price_lists() {
    let catalog = sample_catalog_fixture().expect("fixture parses");
    assert_eq!(catalog.categories.len(), 2);
    assert_eq!(catalog.products.len(), 4);
    assert_eq!(catalog.services.len(), 3);
    assert_eq!(catalog.price_lists.len(), 2);
    assert_eq!(catalog.price_list_items.len(), 4);

    assert!(catalog.products.iter().any(|item| item.is_active));
    assert!(catalog.products.iter().any(|item| !item.is_active));
    assert!(catalog
        .products
        .iter()
        .any(|item| item.stock_quantity >= 0 && item.stock_quantity <= item.low_stock_threshold));
    assert!(catalog.products.iter().any(|item| item.stock_quantity == 0));
    assert!(catalog.products.iter().any(|item| item.stock_quantity == -1));
    assert!(catalog.products.iter().all(|item| item.category_id.is_some()));

    let service_types: HashSet<&str> = catalog
        .services
        .iter()
        .map(|item| item.service_type.as_str())
        .collect();
    for expected in ["hourly", "fixed", "recurring"] {
        assert!(service_types.contains(expected), "missing service type {expected}");
    }
    assert!(catalog.services.iter().any(|item| !item.is_active));

    assert_eq!(
        catalog.price_lists.iter().filter(|list| list.is_default).count(),
        1,
        "fixture has exactly one default price list"
    );
    assert!(catalog
        .price_lists
        .iter()
        .any(|list| list.valid_from.is_some() && list.valid_until.is_some()));
    assert!(catalog
        .price_lists
        .iter()
        .any(|list| list.valid_from.is_none() && list.valid_until.is_none()));

    let product_ids: HashSet<Uuid> = catalog.products.iter().map(|item| item.id).collect();
    let service_ids: HashSet<Uuid> = catalog.services.iter().map(|item| item.id).collect();
    let list_ids: HashSet<Uuid> = catalog.price_lists.iter().map(|item| item.id).collect();
    for item in &catalog.price_list_items {
        assert!(list_ids.contains(&item.price_list_id));
        if let Some(product_id) = item.product_id {
            assert!(product_ids.contains(&product_id));
        }
        if let Some(service_id) = item.service_id {
            assert!(service_ids.contains(&service_id));
        }
        assert_eq!(
            item.product_id.is_some() as u8 + item.service_id.is_some() as u8,
            1,
            "each price-list item targets exactly one catalog entry"
        );
        assert!(item.min_quantity > 0, "price-list quantities are positive");
    }
}

#[test]
fn fixture_ids_are_unique_and_branch_scoped() {
    let branch_a = Uuid::from_u128(0x4769_0001);
    let branch_b = Uuid::from_u128(0x4769_0002);
    let org = Uuid::from_u128(0x4769_0100);
    let bot = Uuid::from_u128(0x4769_0200);
    let first = scoped_sample_catalog(branch_a, Some(org), Some(bot)).expect("scope A");
    let second = scoped_sample_catalog(branch_a, Some(org), Some(bot)).expect("scope A again");
    let other = scoped_sample_catalog(branch_b, Some(org), Some(bot)).expect("scope B");

    assert_eq!(first, second, "same branch fixture must be deterministic");
    assert_eq!(first.branch_id, branch_a);
    assert!(first.categories.iter().all(|row| row.branch_id == branch_a));
    assert!(first.products.iter().all(|row| row.branch_id == branch_a));
    assert!(first.services.iter().all(|row| row.branch_id == branch_a));
    assert!(first.price_lists.iter().all(|row| row.branch_id == branch_a));
    let ids_a: HashSet<Uuid> = first
        .categories
        .iter()
        .map(|row| row.id)
        .chain(first.products.iter().map(|row| row.id))
        .chain(first.services.iter().map(|row| row.id))
        .chain(first.price_lists.iter().map(|row| row.id))
        .chain(first.price_list_items.iter().map(|row| row.id))
        .collect();
    let total_a = first.categories.len()
        + first.products.len()
        + first.services.len()
        + first.price_lists.len()
        + first.price_list_items.len();
    assert_eq!(ids_a.len(), total_a, "all fixture ids are unique");

    assert_ne!(first.categories[0].id, other.categories[0].id);
    assert_ne!(first.products[0].id, other.products[0].id);
    assert_ne!(first.services[0].id, other.services[0].id);
    assert_ne!(first.price_lists[0].id, other.price_lists[0].id);
    assert!(other.categories.iter().all(|row| row.branch_id == branch_b));
    assert!(first
        .price_list_items
        .iter()
        .filter_map(|item| item.product_id)
        .all(|id| first.products.iter().any(|product| product.id == id)));
    assert!(other
        .price_list_items
        .iter()
        .filter_map(|item| item.product_id)
        .all(|id| other.products.iter().any(|product| product.id == id)));
}

#[test]
fn nil_scope_keeps_the_static_fixture_ids() {
    let catalog = sample_catalog_fixture().expect("fixture parses");
    assert_eq!(
        catalog.categories[0].id,
        Uuid::parse_str("00000000-0000-4000-8769-000000000101").expect("valid fixture id")
    );
    assert_eq!(
        scoped_id(catalog.categories[0].id, Uuid::nil()),
        catalog.categories[0].id
    );
}
