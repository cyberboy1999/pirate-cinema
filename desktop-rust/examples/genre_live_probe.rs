use pirate_cinema_core::catalog::{genre_catalog, genre_russian_titles, CatalogKind};
use std::time::Instant;

fn main() {
    // Exercise the same public metadata function as the actual Home shelf.
    // No cache, search results, torrent requests or media.
    let mut failed = false;
    let check_titles = std::env::args()
        .skip(1)
        .any(|arg| arg == "--russian-titles");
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
                if check_titles {
                    let ids = catalog
                        .items
                        .iter()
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
