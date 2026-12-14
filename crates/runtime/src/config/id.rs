pub fn is_id(id: &str) -> bool {
    let allowed = |c: char| c.is_ascii_lowercase() || c.is_ascii_digit() || c == '-';
    !id.is_empty() && id.chars().all(allowed)
}

pub fn check_id<'a>(id: &str, taken: impl IntoIterator<Item = &'a str>) -> Result<(), String> {
    if id.is_empty() {
        Err("An id cannot be empty.".into())
    } else if !is_id(id) {
        Err("An id is lowercase letters, digits, and dashes.".into())
    } else if taken.into_iter().any(|t| t == id) {
        Err(format!("The view {id} has that id already."))
    } else {
        Ok(())
    }
}

pub fn suggest_id<'a>(name: &str, taken: impl IntoIterator<Item = &'a str> + Clone) -> String {
    let mut stem = String::new();
    for c in name.chars().flat_map(char::to_lowercase) {
        match c {
            'a'..='z' | '0'..='9' => stem.push(c),
            _ if !stem.is_empty() && !stem.ends_with('-') => stem.push('-'),
            _ => {}
        }
    }
    let stem = match stem.trim_end_matches('-') {
        "" => "view",
        stem => stem,
    };
    let free = |id: &str| !taken.clone().into_iter().any(|t| t == id);
    (1..)
        .map(|n| match n {
            1 => stem.to_owned(),
            n => format!("{stem}-{n}"),
        })
        .find(|id| free(id))
        .expect("a free id comes before the numbers run out")
}
