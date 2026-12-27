use eidetic::image_content;
use eidetic::{Result, Store};
use kernel::types::ImageRef;

pub async fn save_image(
    store: &mut dyn Store,
    png: &[u8],
    width: u32,
    height: u32,
) -> Result<ImageRef> {
    let hash = image_content::save_image_bytes(store, png).await?;
    Ok(ImageRef::new(*hash.as_bytes(), width, height))
}

pub async fn load_image(store: &mut dyn Store, image: &ImageRef) -> Result<Option<Vec<u8>>> {
    image_content::load_image_bytes(store, &image.hex()).await
}

pub async fn delete_image(store: &mut dyn Store, image: &ImageRef) -> Result<bool> {
    delete_image_hex(store, &image.hex()).await
}

pub async fn delete_image_hex(store: &mut dyn Store, hex: &str) -> Result<bool> {
    image_content::delete_image_bytes(store, hex).await
}

pub async fn stored_image_hexes(store: &mut dyn Store) -> Result<Vec<String>> {
    image_content::stored_image_hexes(store).await
}

#[cfg(test)]
mod tests {
    use super::*;

    use muniment::MemoryBackend as MemStore;

    #[test]
    fn save_then_load_round_trips_the_bytes() {
        pollster::block_on(async {
            let mut store = MemStore::default();
            let png = b"\x89PNG\r\n\x1a\n fake favicon bytes";
            let image = save_image(&mut store, png, 32, 32).await.unwrap();
            assert_eq!(image.width, 32);
            assert_eq!(image.height, 32);
            assert_eq!(
                load_image(&mut store, &image).await.unwrap().as_deref(),
                Some(png.as_slice()),
                "the stored bytes come back unchanged"
            );
        });
    }

    #[test]
    fn identical_bytes_dedup_to_one_blob() {
        pollster::block_on(async {
            let mut store = MemStore::default();
            let png = b"same pixels";
            let a = save_image(&mut store, png, 16, 16).await.unwrap();
            let b = save_image(&mut store, png, 16, 16).await.unwrap();
            assert_eq!(a, b, "identical bytes produce the same reference");
            assert_eq!(
                stored_image_hexes(&mut store).await.unwrap().len(),
                1,
                "and one blob, not two"
            );
        });
    }

    #[test]
    fn distinct_bytes_get_distinct_keys() {
        pollster::block_on(async {
            let mut store = MemStore::default();
            let a = save_image(&mut store, b"one", 1, 1).await.unwrap();
            let b = save_image(&mut store, b"two", 1, 1).await.unwrap();
            assert_ne!(a.digest, b.digest, "different bytes hash differently");
            let mut hexes = stored_image_hexes(&mut store).await.unwrap();
            hexes.sort();
            assert_eq!(hexes.len(), 2);
            assert!(hexes.contains(&a.hex()));
            assert!(hexes.contains(&b.hex()));
        });
    }

    #[test]
    fn delete_drops_the_blob() {
        pollster::block_on(async {
            let mut store = MemStore::default();
            let image = save_image(&mut store, b"disposable", 8, 8).await.unwrap();
            assert!(delete_image(&mut store, &image).await.unwrap());
            assert!(
                load_image(&mut store, &image).await.unwrap().is_none(),
                "gone after delete"
            );
            assert!(
                !delete_image(&mut store, &image).await.unwrap(),
                "deleting again is a no-op"
            );
        });
    }
}
