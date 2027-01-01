use pirate_cinema_core::catalog::{genre_catalog, CatalogKind};
use std::time::Instant;

fn main() {
    // Exercise the same public metadata function as the actual Home shelf.
    // No cache, search results, torrent requests or media.
    let mut failed = false;
    for (kind, genre) in [
        (CatalogKind::Movie, "Adventure"),
        (CatalogKind::Series, "Adventure"),
        (CatalogKind::Movie, "Sci-Fi"),
        (CatalogKind::Series, "Reality-TV"),
    ] {
        let start = Instant::now();
        match genre_catalog(kind, genre, None, false) {
            Ok(catalog) => {
                let matching = catalog
                    .items
                    .iter()
                    .filter(|item| item.genres.iter().any(|name| name == genre))
                    .count();
                println!(
                    "{kind:?} {genre}: {} items, {} explicit genre matches, {:?}, {}ms",
                    catalog.items.len(),
                    matching,
                    catalog.source,
                    start.elapsed().as_millis()
                );
                failed |= catalog.items.is_empty() || matching == 0;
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
