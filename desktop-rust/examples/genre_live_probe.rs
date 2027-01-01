use pirate_cinema_core::catalog::{
    genre_catalog, genre_russian_titles, popular_shelf_catalog, CatalogKind,
};
use std::time::Instant;

fn main() {
    // Exercise the same public metadata function as the actual Home shelf.
    // No cache, search results, torrent requests or media.
    let mut failed = false;
    let args = std::env::args().skip(1).collect::<Vec<_>>();
    let check_titles = args.iter().any(|arg| arg == "--russian-titles");
    let popular = args.iter().any(|arg| arg == "--popular");
    let checks = if popular {
        vec![
            (CatalogKind::Movie, "Popular"),
            (CatalogKind::Series, "Popular"),
        ]
    } else {
        vec![
            (CatalogKind::Movie, "Adventure"),
            (CatalogKind::Series, "Adventure"),
            (CatalogKind::Movie, "Sci-Fi"),
            (CatalogKind::Series, "Reality-TV"),
        ]
    };
    for (kind, genre) in checks {
        let start = Instant::now();
        let result = if popular {
            popular_shelf_catalog(kind, None, false)
        } else {
            genre_catalog(kind, genre, None, false)
        };
        match result {
            Ok(catalog) => {
                let matching = catalog
                    .items
                    .iter()
                    .filter(|item| popular || item.genres.iter().any(|name| name == genre))
                    .count();
                println!(
                    "{kind:?} {genre}: {} items, {} matching items, {:?}, {}ms",
                    catalog.items.len(),
                    matching,
                    catalog.source,
                    start.elapsed().as_millis()
                );
                failed |= catalog.items.is_empty() || matching == 0;
                if check_titles {
                    let ids = catalog
                        .items
                        .iter()
                        .take(if popular { 18 } else { 50 })
                        .map(|item| item.id.clone())
                        .collect::<Vec<_>>();
                    let start = Instant::now();
                    let labels = genre_russian_titles(&ids, None);
                    let covered = ids.iter().filter(|id| labels.contains_key(*id)).count();
                    println!(
                        "Russian labels: {covered}/{}, {}ms",
                        ids.len(),
                        start.elapsed().as_millis()
                    );
                    failed |= covered == 0 || labels.len() != covered;
                }
            }
            Err(error) => {
                eprintln!(
                    "{kind:?} {genre}: {error}, {}ms",
                    start.elapsed().as_millis()
                );
                failed = true;
            }
        }
    }
    if failed {
        std::process::exit(1);
    }
}
