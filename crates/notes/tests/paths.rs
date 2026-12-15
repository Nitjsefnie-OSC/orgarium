use notebook::{expand_home, tilde};
use std::path::{MAIN_SEPARATOR, Path, PathBuf};

#[test]
fn the_home_folder_is_read_and_written_as_tilde_one_way() {
    let home = Path::new("/home/ada");
    let sep = MAIN_SEPARATOR;
    let read: [(&str, Option<PathBuf>); 5] = [
        ("~", Some(home.to_path_buf())),
        ("~/notes", Some(home.join("notes"))),
        (&format!("~{sep}notes"), Some(home.join("notes"))),
        ("~ada/notes", None),
        ("/srv/notes", None),
    ];
    for (written, path) in read {
        assert_eq!(expand_home(written, Some(home)), path, "{written}");
    }
    assert_eq!(expand_home("~/notes", None), None, "no home folder");

    let written = [
        (home.to_path_buf(), Some("~".to_owned())),
        (home.join("notes").join("a"), Some(format!("~{sep}notes{sep}a"))),
        (PathBuf::from("/srv/notes"), None),
    ];
    for (path, shown) in written {
        assert_eq!(tilde(&path, Some(home), sep), shown, "{}", path.display());
    }
    assert_eq!(tilde(&home.join("x"), Some(home), '/').as_deref(), Some("~/x"));
}
