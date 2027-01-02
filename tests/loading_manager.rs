//! `Loader`, `LoadingManager`, `Cache` and `LoaderUtils`: three's QUnit tests
//! (`test/unit/src/loaders/`), and what a load tells its manager, which three
//! has no test of.
//!
//! No GPU. Of `Loader.tests.js` and `LoadingManager.tests.js`, the request
//! settings and the abort controller have no counterpart here (the modules'
//! docs say why).

use std::cell::RefCell;
use std::path::{Path, PathBuf};
use std::rc::Rc;

use three_rs::loaders::{
    default_loading_manager, loader_utils, Cache, CubeTextureLoader, FileLoader, FontLoader,
    Loader, LoadingManager, MtlLoader, ObjLoader, ObjectLoader, TextureLoader, XyzLoader,
};
use three_rs::testing::three_js_dir;
use three_rs::Error;

fn examples() -> PathBuf {
    three_js_dir().join("examples")
}

/// A manager that writes down its callbacks, with paths cut to their names.
fn recording() -> (LoadingManager, Rc<RefCell<Vec<String>>>) {
    let manager = LoadingManager::new();
    let log = Rc::new(RefCell::new(Vec::new()));
    fn name(url: &str) -> &str {
        url.rsplit('/').next().unwrap()
    }
    let events = log.clone();
    manager.set_on_start(move |url, loaded, total| {
        let event = format!("start {} {loaded}/{total}", name(url));
        events.borrow_mut().push(event);
    });
    let events = log.clone();
    manager.set_on_progress(move |url, loaded, total| {
        let event = format!("progress {} {loaded}/{total}", name(url));
        events.borrow_mut().push(event);
    });
    let events = log.clone();
    manager.set_on_error(move |url| events.borrow_mut().push(format!("error {}", name(url))));
    let events = log.clone();
    manager.set_on_load(move || events.borrow_mut().push("load".into()));
    (manager, log)
}

#[test]
fn loader_defaults() {
    let loader = FileLoader::new();
    assert_eq!(loader.settings().manager, default_loading_manager());
    assert_eq!(loader.settings().path, Path::new(""));
    assert_eq!(loader.settings().resource_path, Path::new(""));
    assert_ne!(LoadingManager::new(), default_loading_manager());
}

#[test]
fn add_get_and_remove_handler() {
    let manager = LoadingManager::new();
    let jpg = |file: &str| file.to_lowercase().ends_with(".jpg");
    let id = manager.add_handler(jpg, TextureLoader::new());

    let handler = manager.get_handler("foo.jpg").unwrap();
    let again = manager.get_handler("foo.JPG").unwrap();
    assert!(Rc::ptr_eq(&handler, &again));
    assert!(manager.get_handler("foo.jpg.png").is_none());
    assert!(manager.get_handler("foo.jpeg").is_none());

    // The first added wins, and the others are there once it is gone.
    manager.add_handler(|_| true, TextureLoader::new());
    assert!(Rc::ptr_eq(&handler, &manager.get_handler("a.jpg").unwrap()));
    manager.remove_handler(id);
    assert!(!Rc::ptr_eq(
        &handler,
        &manager.get_handler("a.jpg").unwrap()
    ));
}

#[test]
fn extract_url_base() {
    use loader_utils::extract_url_base;
    assert_eq!("/path/to/", extract_url_base("/path/to/model.glb"));
    assert_eq!("./", extract_url_base("model.glb"));
    assert_eq!("/", extract_url_base("/model.glb"));
}

/// Each expected value is what three's `LoaderUtils.resolveURL` returns.
#[test]
fn resolve_url() {
    for (url, path, want) in [
        ("", "a/", ""),
        ("b.png", "a/", "a/b.png"),
        ("b.png", "", "b.png"),
        ("/b.png", "a/", "a//b.png"),
        ("/b.png", "https://x.org/a/c/", "https://x.org/b.png"),
        ("/b.png", "HTTP://x.org", "HTTP://x.org/b.png"),
        ("/b.png", "https:///a", "https:///a/b.png"),
        ("b.png", "https://x.org/a/", "https://x.org/a/b.png"),
        ("//y.org/b.png", "https://x.org/a/", "//y.org/b.png"),
        ("Https://y.org/b.png", "a/", "Https://y.org/b.png"),
        (
            "data:image/png;base64,AA==",
            "a/",
            "data:image/png;base64,AA==",
        ),
        ("data:nothing", "a/", "a/data:nothing"),
        ("data:,a\nb", "a/", "a/data:,a\nb"),
        ("blob:https://x.org/1", "a/", "blob:https://x.org/1"),
    ] {
        assert_eq!(
            loader_utils::resolve_url(url, path),
            want,
            "{url:?} {path:?}"
        );
    }
}

#[test]
fn cache() {
    assert!(!Cache::enabled(), "off by default");
    Cache::add("file:a", vec![1]);
    Cache::set_enabled(true);
    assert!(Cache::get("file:a").is_none(), "nothing is added while off");

    Cache::add("file:a", vec![1]);
    Cache::add("file:a", vec![2]);
    Cache::add("file:blob:https://x.org/1", vec![3]);
    assert_eq!(**Cache::get("file:a").unwrap(), [2]);
    assert!(Cache::get("file:blob:https://x.org/1").is_none());

    Cache::set_enabled(false);
    assert!(Cache::get("file:a").is_none(), "nothing is found while off");
    Cache::set_enabled(true);
    assert!(Cache::get("file:a").is_some());
    Cache::remove("file:a");
    assert!(Cache::get("file:a").is_none());

    // A loader reads a path the cache has from the cache, and adds one it has
    // not. Neither file exists.
    Cache::add("file:nowhere/a.xyz", b"1 2 3".to_vec());
    let geometry = XyzLoader::new().set_path("nowhere").load("a.xyz").unwrap();
    assert_eq!(geometry.position().unwrap().count(), 1);
    assert!(FileLoader::new().load("nowhere/b.xyz").is_err());
    assert!(Cache::get("file:nowhere/b.xyz").is_none());
    let path = examples().join("models/xyz/helix_201.xyz");
    let bytes = FileLoader::new().load(&path).unwrap();
    let key = format!("file:{}", path.display());
    assert_eq!(**Cache::get(&key).unwrap(), bytes);

    Cache::clear();
    assert!(Cache::get(&key).is_none());
    Cache::set_enabled(false);
}

#[test]
fn a_load_is_an_item_of_its_manager() {
    let (manager, log) = recording();
    let mut loader = XyzLoader::with_manager(manager.clone());
    loader.set_path(examples().join("models/xyz"));

    loader.load("helix_201.xyz").unwrap();
    assert_eq!(
        log.take(),
        [
            "start helix_201.xyz 0/1",
            "progress helix_201.xyz 1/1",
            "load"
        ]
    );

    assert!(matches!(loader.load("none.xyz"), Err(Error::Io { .. })));
    assert_eq!(
        log.take(),
        [
            "start none.xyz 1/2",
            "error none.xyz",
            "progress none.xyz 2/2",
            "load"
        ]
    );

    // An item of the caller's own makes one batch of several loads.
    manager.item_start("all");
    loader.load("helix_201.xyz").unwrap();
    loader.load("helix_201.xyz").unwrap();
    manager.item_end("all");
    assert_eq!(
        log.take(),
        [
            "start all 2/3",
            "progress helix_201.xyz 3/4",
            "progress helix_201.xyz 4/5",
            "progress all 5/5",
            "load"
        ]
    );
}

/// `onError` is for a file that cannot be parsed as well, once.
#[test]
fn a_parse_error_reaches_the_manager() {
    let (manager, log) = recording();
    let path = examples().join("models/xyz/helix_201.xyz");
    assert!(matches!(
        FontLoader::with_manager(manager).load(&path),
        Err(Error::Json { path: Some(_), .. })
    ));
    assert_eq!(
        log.take(),
        [
            "start helix_201.xyz 0/1",
            "error helix_201.xyz",
            "progress helix_201.xyz 1/1",
            "load"
        ]
    );
}

#[test]
fn the_files_a_file_names_are_items_too() {
    let (manager, log) = recording();
    let materials = MtlLoader::with_manager(manager.clone())
        .set_path(examples().join("models/obj/walt"))
        .load("WaltHead.mtl")
        .unwrap();
    materials.preload().unwrap();
    log.take();

    // ObjectLoader's images, inside the item of the JSON.
    let json = serde_json::json!({
        "metadata": { "type": "Object" },
        "images": [{ "uuid": "i", "url": "crate.gif" }],
        "object": { "uuid": "o", "type": "Group" },
    });
    let directory = PathBuf::from(env!("CARGO_TARGET_TMPDIR"));
    std::fs::write(directory.join("loading_manager.json"), json.to_string()).unwrap();
    let mut loader = ObjectLoader::with_manager(manager);
    loader.set_resource_path(examples().join("textures"));
    loader.load(directory.join("loading_manager.json")).unwrap();
    assert_eq!(
        log.take(),
        [
            "start loading_manager.json 1/2",
            "progress crate.gif 2/3",
            "progress loading_manager.json 3/3",
            "load"
        ]
    );
}

#[test]
fn six_faces_are_six_items() {
    let (manager, log) = recording();
    CubeTextureLoader::new()
        .set_manager(manager)
        .set_path(examples().join("textures/cube/Park2"))
        .load(["posx", "negx", "posy", "negy", "posz", "negz"].map(|face| format!("{face}.jpg")))
        .unwrap();
    let log = log.take();
    assert_eq!(log.iter().filter(|e| e.starts_with("progress")).count(), 6);
}

#[test]
fn the_url_modifier_picks_the_file() {
    let manager = LoadingManager::new();
    let helix = examples().join("models/xyz/helix_201.xyz");
    let to = helix.to_str().unwrap().to_string();
    manager.set_url_modifier(move |url| match url {
        "a/b.xyz" => to.clone(),
        _ => url.to_string(),
    });
    assert_eq!(manager.resolve_url("c"), "c");
    let mut loader = XyzLoader::with_manager(manager.clone());
    loader.set_path("a");
    assert!(loader.load("b.xyz").is_ok());
    manager.clear_url_modifier();
    assert!(loader.load("b.xyz").is_err());
}

/// A callback may use the manager it was called by.
#[test]
fn a_callback_may_load() {
    let manager = LoadingManager::new();
    let loads = Rc::new(RefCell::new(0));
    let (inner, count) = (manager.clone(), loads.clone());
    manager.set_on_load(move || {
        *count.borrow_mut() += 1;
        if *count.borrow() == 1 {
            let mut loader = XyzLoader::with_manager(inner.clone());
            loader.set_path(examples().join("models/xyz"));
            loader.load("helix_201.xyz").unwrap();
        }
    });
    manager.item_start("a");
    manager.item_end("a");
    assert_eq!(*loads.borrow(), 2);
}

/// OBJ and MTL together, over a whole vendor model.
#[test]
fn obj_with_its_materials() {
    let directory = examples().join("models/obj/male02");
    let materials = MtlLoader::new().load(directory.join("male02.mtl")).unwrap();
    let obj = ObjLoader::new()
        .set_materials(materials)
        .load(directory.join("male02.obj"))
        .unwrap();
    assert_eq!(obj.material_libraries, ["male02.mtl"]);
    assert!(!obj.group.children().is_empty());
    for mesh in obj.group.children() {
        let mesh = mesh.borrow();
        let three_rs::Payload::Mesh(mesh) = &mesh.payload else {
            panic!("not a mesh");
        };
        let materials = mesh.material.iter().chain(&mesh.materials);
        assert!(materials.clone().count() > 0);
        assert!(materials.clone().all(|material| material.map.is_some()));
    }
}
