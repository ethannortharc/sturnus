//! Where the add-ons live: `setup` takes STURNUS_ADDONS when it names a folder (a second deck to try things on), else
//! `addons` in the share folder it is given. (The Python test checks `AD.HOME == ENV['STURNUS_ADDONS']`; the
//! environment is the process's, so this is a test binary of its own, with one test.)

use std::path::Path;
use std::sync::Arc;

use serde_json::json;
use sturnus_addons::setup;

#[test]
fn the_folder_is_the_one_the_environment_names_else_the_share_s() {
    let ad = || {
        setup(
            "/tmp/amail-x",
            Arc::new(|zh: &str, _: &str| zh.to_string()),
            Arc::new(|| json!({})),
            Arc::new(|_| Ok(())),
            Path::new("/share/sturnus"),
        )
    };
    // SAFETY: the only test of this binary: no other thread reads the environment meanwhile.
    unsafe {
        std::env::remove_var("STURNUS_ADDONS");
    }
    assert_eq!(ad().home, Path::new("/share/sturnus/addons"));
    assert_eq!(ad().amail, Path::new("/tmp/amail-x"));
    unsafe {
        std::env::set_var("STURNUS_ADDONS", "");
    }
    assert_eq!(ad().home, Path::new("/share/sturnus/addons")); // (`os.environ.get(…) or …`: empty is not set)
    unsafe {
        std::env::set_var("STURNUS_ADDONS", "/trial/addons");
    }
    assert_eq!(ad().home, Path::new("/trial/addons"));
    assert_eq!(*ad().times.lock().unwrap(), sturnus_addons::TIMES);
}
