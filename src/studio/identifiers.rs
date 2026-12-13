pub(crate) fn valid_id(id: &str) -> bool {
    id.len() == 32
        && id
            .bytes()
            .all(|byte| byte.is_ascii_digit() || matches!(byte, b'a'..=b'f'))
}

pub(crate) fn private_image_id(path: &str) -> Option<&str> {
    let id = path.strip_prefix("/studio/media/")?.strip_suffix(".png")?;
    valid_id(id).then_some(id)
}
