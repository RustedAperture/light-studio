#[cfg(test)]
#[test]
fn mask_import() {
    let mut mask = vec![1.0];
    let mut png = std::io::Cursor::new(Vec::new());
    image::GrayImage::from_raw(2, 1, vec![0, 255])
        .unwrap()
        .write_to(&mut png, image::ImageFormat::Png)
        .unwrap();
    import(&mut mask, png.into_inner()).unwrap();
    assert_eq!((mask[0], mask[255]), (0., 1.));
    let prev = mask.clone();
    assert!(import(&mut mask, vec![1]).is_err());
    assert_eq!(mask, prev);
}
pub fn import(mask: &mut Vec<f32>, bytes: Vec<u8>) -> image::ImageResult<()> {
    let gray = image::load_from_memory_with_format(&bytes, image::ImageFormat::Png)?.into_luma8();
    *mask = image::imageops::resize(&gray, 256, 256, image::imageops::FilterType::Triangle)
        .into_raw()
        .into_iter()
        .map(|v| v as f32 / 255.)
        .collect();
    Ok(())
}
