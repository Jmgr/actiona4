use std::{fs, iter};

use action_definition::{actions::mouse::click::Click, tree::ActionTree};
use serde_json::json;
use types::{point, rect, size};

use super::*;

fn save_metadata(program: &str) -> Metadata {
    Metadata {
        program: program.to_owned(),
        version: "0.1.0".to_owned(),
        environment: EnvironmentInfo {
            os_name: "linux".to_owned(),
            os_arch: "x86_64".to_owned(),
            os_version: None,
            os_distribution: None,
            display_session: None,
        },
        monitors: vec![MonitorInfo {
            rect: rect(point(-1920, 0), size(1920_u32, 1080_u32)),
            scale_factor: Some(1.25),
            is_primary: true,
        }],
    }
}

#[tokio::test]
async fn load_rejects_an_unsupported_version_before_decoding_actions() {
    let directory = tempfile::tempdir().unwrap();
    let path = directory.path().join("script.actiona");
    let actual = FORMAT_VERSION + 1;
    Database::create(&path)
        .unwrap()
        .set_document(&json!({"format_version": actual, "content": null}))
        .unwrap();

    assert!(matches!(
        Script::load(&path, None).await,
        Err(Error::UnsupportedVersion { actual: found, expected: FORMAT_VERSION })
            if found == actual
    ));
}

fn script_json(actions: &ActionTree, program: &str) -> Value {
    json!({
        "format_version": FORMAT_VERSION,
        "metadata": save_metadata(program),
        "content": {
            "actions": actions,
            "attachments": {},
        },
    })
}

#[test]
fn ignores_unknown_fields_in_script_documents() {
    let mut document = script_json(&ActionTree::default(), "test");
    let id = Uuid::new_v4();
    document["content"]["attachments"][id.to_string()] = json!(Attachment {
        name: "note".to_owned(),
        filename: None,
        kind: AttachmentKind::Text { grapheme_count: 1 },
    });
    let original = document.clone();
    for path in [
        "",
        "/metadata",
        "/metadata/environment",
        "/metadata/monitors/0",
        "/metadata/monitors/0/rect",
        "/metadata/monitors/0/rect/top_left",
        "/metadata/monitors/0/rect/size",
        "/content",
        "/content/actions",
        &format!("/content/attachments/{id}"),
        &format!("/content/attachments/{id}/kind/Text"),
    ] {
        document.pointer_mut(path).expect("fixture path")["extra"] = json!(true);
    }
    let decoded = ScriptDocument::decode(&document).expect("extended script");
    assert_eq!(json!(decoded), original);
}

fn append_labeled_action(actions: &mut ActionTree, label: &str) {
    let action = actions
        .append_new_action(&Click::DEFINITION, actions.root())
        .unwrap();
    actions.set_node_label(action, label).unwrap();
}

fn create_script(path: &Path) -> Value {
    let mut actions = ActionTree::default();
    append_labeled_action(&mut actions, "original");
    let document = script_json(&actions, "original-app");
    Database::create(path)
        .unwrap()
        .set_document(&document)
        .unwrap();
    document
}

async fn load_script(path: &Path) -> Script {
    Script::load(path, None).await.unwrap()
}

fn read_document(path: &Path) -> Value {
    Database::open_read_only(path)
        .unwrap()
        .get_document()
        .unwrap()
}

fn progress_events<T>(mut receiver: mpsc::UnboundedReceiver<T>) -> Vec<T> {
    assert!(receiver.is_closed());
    iter::from_fn(|| receiver.try_recv().ok()).collect()
}

#[tokio::test]
async fn disabled_action_survives_save_and_load() {
    let directory = tempfile::tempdir().unwrap();
    let path = directory.path().join("script.actiona");
    let mut script = Script::new();
    append_labeled_action(script.actions_mut(), "disabled");
    let id = script.actions().node_by_label("disabled").unwrap();
    script.actions_mut().set_node_enabled(id, false).unwrap();
    let (sender, _) = mpsc::unbounded_channel();
    script
        .save_as(&path, false, save_metadata("test"), sender)
        .await
        .unwrap();
    let loaded = load_script(&path).await;
    let tree = loaded.actions();
    let id = tree.node_by_label("disabled").unwrap();
    assert!(!tree.get_node(id).unwrap().is_enabled());
}

#[tokio::test]
async fn load_restores_actions_and_reports_progress() {
    let directory = tempfile::tempdir().unwrap();
    let path = directory.path().join("script.actiona");
    let original = create_script(&path);

    let (sender, receiver) = mpsc::unbounded_channel();
    let script = Script::load(&path, Some(sender)).await.unwrap();

    let saved = script.saved_file.as_ref().unwrap();
    assert_eq!(script.path(), Some(path.as_path()));
    assert_eq!(saved.document_json.as_ref(), &original);
    assert!(script.actions().node_by_label("original").is_some());
    let metadata = script.metadata().unwrap();
    assert_eq!(metadata.program, "original-app");
    assert_eq!(metadata.environment.os_arch, "x86_64");
    assert_eq!(
        json!(metadata.monitors),
        json!([{
            "rect": {
                "top_left": {"x": -1920, "y": 0},
                "size": {"width": 1920, "height": 1080},
            },
            "scale_factor": 1.25,
            "is_primary": true,
        }])
    );
    assert!(matches!(
        progress_events(receiver).as_slice(),
        [LoadProgress::Reading, LoadProgress::Deserializing,]
    ));
}

#[tokio::test]
async fn load_rejects_missing_save_metadata() {
    let directory = tempfile::tempdir().unwrap();
    let path = directory.path().join("script.actiona");
    Database::create(&path)
        .unwrap()
        .set_document(&json!({
            "format_version": FORMAT_VERSION,
            "content": {
                "actions": ActionTree::default(),
                "attachments": {},
            },
        }))
        .unwrap();

    let (sender, receiver) = mpsc::unbounded_channel();
    assert!(matches!(
        Script::load(&path, Some(sender)).await,
        Err(Error::InvalidDocument(_))
    ));
    assert!(matches!(
        progress_events(receiver).as_slice(),
        [LoadProgress::Reading, LoadProgress::Deserializing]
    ));
}

#[tokio::test]
async fn save_as_gives_an_untitled_script_a_path_and_baseline() {
    let directory = tempfile::tempdir().unwrap();
    let path = directory.path().join("script.actiona");
    let mut script = Script::new();
    let document = script_json(script.actions(), "test");

    let (sender, receiver) = mpsc::unbounded_channel();
    assert!(script.save(save_metadata("test"), sender).await.is_err());
    assert!(progress_events(receiver).is_empty());
    assert!(script.path().is_none());
    assert!(script.metadata().is_none());

    let (sender, receiver) = mpsc::unbounded_channel();
    script
        .save_as(&path, false, save_metadata("test"), sender)
        .await
        .unwrap();

    let saved = script.saved_file.as_ref().unwrap();
    assert_eq!(script.path(), Some(path.as_path()));
    assert_eq!(saved.document_json.as_ref(), &document);
    assert_eq!(read_document(&path), document);
    assert_eq!(script.metadata().unwrap().program, "test");
    assert!(matches!(
        progress_events(receiver).as_slice(),
        [SaveProgress::Serializing, SaveProgress::Writing,]
    ));
}

#[tokio::test]
async fn save_copy_as_leaves_an_untitled_script_unsaved() {
    let directory = tempfile::tempdir().unwrap();
    let path = directory.path().join("copy.actiona");
    let mut script = Script::new();
    append_labeled_action(script.actions_mut(), "edited");
    let document = script_json(script.actions(), "test");

    let (sender, _) = mpsc::unbounded_channel();
    script
        .save_copy_as(&path, false, save_metadata("test"), sender)
        .await
        .unwrap();

    assert!(script.path().is_none());
    assert!(script.metadata().is_none());
    assert_eq!(read_document(&path), document);
}

#[tokio::test]
async fn save_updates_the_file_and_uses_the_new_baseline_for_the_next_save() {
    let directory = tempfile::tempdir().unwrap();
    let path = directory.path().join("script.actiona");
    let original = create_script(&path);

    let mut script = load_script(&path).await;
    assert_eq!(
        script.saved_file.as_ref().unwrap().document_json.as_ref(),
        &original
    );
    for label in ["first_edit", "second_edit"] {
        append_labeled_action(script.actions_mut(), label);
        let updated = script_json(script.actions(), "test");
        assert_ne!(
            script.saved_file.as_ref().unwrap().document_json.as_ref(),
            &updated
        );

        let (sender, receiver) = mpsc::unbounded_channel();
        script.save(save_metadata("test"), sender).await.unwrap();

        assert_eq!(read_document(&path), updated);
        assert_eq!(script.metadata().unwrap().program, "test");
        assert_eq!(
            script.saved_file.as_ref().unwrap().document_json.as_ref(),
            &updated
        );
        assert!(matches!(
            progress_events(receiver).as_slice(),
            [SaveProgress::Serializing, SaveProgress::Writing,]
        ));
    }
}

#[tokio::test]
async fn save_as_preserves_attachments_and_switches_to_the_copy() {
    let directory = tempfile::tempdir().unwrap();
    let source = directory.path().join("source.actiona");
    let destination = directory.path().join("copy.actiona");
    let mut original = create_script(&source);
    let attachment = b"script resource";
    let database = Database::open_read_write(&source).unwrap();
    let attachment_id = database
        .write_attachment(attachment.as_slice(), None::<&fn(u64)>)
        .unwrap();
    let attachments = json!({
        (attachment_id.to_string()): {
            "name": "Script resource",
            "filename": "resource.txt",
            "kind": {"Text": {"grapheme_count": attachment.len()}},
        },
    });
    original["content"]["attachments"] = attachments.clone();
    database.set_document(&original).unwrap();
    drop(database);

    let mut script = load_script(&source).await;
    append_labeled_action(script.actions_mut(), "edited");
    let mut updated = script_json(script.actions(), "test");
    updated["content"]["attachments"] = attachments;
    let (sender, receiver) = mpsc::unbounded_channel();
    script
        .save_as(&destination, false, save_metadata("test"), sender)
        .await
        .unwrap();

    let saved = script.saved_file.as_ref().unwrap();
    assert_eq!(script.path(), Some(destination.as_path()));
    assert_eq!(script.metadata().unwrap().program, "test");
    assert_eq!(saved.document_json.as_ref(), &updated);
    assert_eq!(read_document(&source), original);
    let copy = Database::open_read_only(&destination).unwrap();
    assert_eq!(copy.get_document().unwrap(), updated);
    let mut output = Vec::new();
    copy.read_attachment(attachment_id, &mut output, None::<&fn(u64)>)
        .unwrap();
    assert_eq!(&output, attachment);

    let events = progress_events(receiver);
    let [
        SaveProgress::Serializing,
        copying @ ..,
        SaveProgress::Writing,
    ] = events.as_slice()
    else {
        panic!("expected serialization, copying, and writing");
    };
    assert!(
        copying
            .iter()
            .all(|event| matches!(event, SaveProgress::Copying(_)))
    );
    assert!(matches!(
        copying.last(),
        Some(SaveProgress::Copying(copy))
            if copy.total_bytes == source.metadata().unwrap().len() && copy.copied_bytes == copy.total_bytes
    ));
}

#[tokio::test]
async fn save_as_to_the_source_path_checks_for_conflicts() {
    let directory = tempfile::tempdir().unwrap();
    let path = directory.path().join("script.actiona");
    let original = create_script(&path);

    let mut script = load_script(&path).await;
    append_labeled_action(script.actions_mut(), "local_edit");
    let mut external_actions = ActionTree::default();
    append_labeled_action(&mut external_actions, "external_edit");
    let external = script_json(&external_actions, "external-app");
    Database::open_read_write(&path)
        .unwrap()
        .set_document(&external)
        .unwrap();

    let alias = directory.path().join("link.actiona");
    fs::hard_link(&path, &alias).unwrap();
    for destination in [&path, &alias] {
        let (sender, receiver) = mpsc::unbounded_channel();
        let error = script
            .save_as(destination, true, save_metadata("test"), sender)
            .await
            .unwrap_err();

        assert!(matches!(
            error,
            Error::Database(database::Error::DocumentConflict)
        ));
        assert_eq!(read_document(&path), external);
        assert_eq!(script.metadata().unwrap().program, "original-app");
        assert_eq!(
            script.saved_file.as_ref().unwrap().document_json.as_ref(),
            &original
        );
        assert!(script.actions().node_by_label("local_edit").is_some());
        assert!(matches!(
            progress_events(receiver).as_slice(),
            [SaveProgress::Serializing, SaveProgress::Writing]
        ));
    }
}

#[tokio::test]
async fn save_copy_as_requires_overwrite_permission_and_keeps_the_source() {
    let directory = tempfile::tempdir().unwrap();
    let source = directory.path().join("source.actiona");
    let destination = directory.path().join("copy.actiona");
    let original = create_script(&source);
    let existing = b"existing file";
    fs::write(&destination, existing).unwrap();

    let mut script = load_script(&source).await;
    append_labeled_action(script.actions_mut(), "edited");
    let updated = script_json(script.actions(), "test");

    let (sender, _receiver) = mpsc::unbounded_channel();
    assert!(
        script
            .save_copy_as(&destination, false, save_metadata("test"), sender)
            .await
            .is_err()
    );
    assert_eq!(&fs::read(&destination).unwrap(), existing);

    let (sender, _) = mpsc::unbounded_channel();
    script
        .save_copy_as(&destination, true, save_metadata("test"), sender)
        .await
        .unwrap();
    assert_eq!(read_document(&destination), updated);
    assert_eq!(read_document(&source), original);
    let saved = script.saved_file.as_ref().unwrap();
    assert_eq!(script.path(), Some(source.as_path()));
    assert_eq!(script.metadata().unwrap().program, "original-app");
    assert_eq!(saved.document_json.as_ref(), &original);
}

#[tokio::test]
async fn save_copy_as_rejects_the_source_path() {
    let directory = tempfile::tempdir().unwrap();
    let path = directory.path().join("script.actiona");
    let original = create_script(&path);

    let mut script = load_script(&path).await;
    append_labeled_action(script.actions_mut(), "edited");
    let subdir = directory.path().join("subdir");
    fs::create_dir(&subdir).unwrap();
    let alias = subdir.join("..").join("script.actiona");
    let link = directory.path().join("link.actiona");
    fs::hard_link(&path, &link).unwrap();
    for destination in [&path, &alias, &link] {
        let (sender, receiver) = mpsc::unbounded_channel();
        assert!(matches!(
            script
                .save_copy_as(destination, true, save_metadata("test"), sender)
                .await,
            Err(Error::CopyOverCurrentFile)
        ));
        assert_eq!(read_document(&path), original);
        assert!(progress_events(receiver).is_empty());
    }
}

#[tokio::test]
async fn save_as_through_a_hard_link_updates_the_original_in_place() {
    let directory = tempfile::tempdir().unwrap();
    let path = directory.path().join("script.actiona");
    let alias = directory.path().join("link.actiona");
    create_script(&path);
    fs::hard_link(&path, &alias).unwrap();
    let mut script = load_script(&path).await;
    append_labeled_action(script.actions_mut(), "edited");
    script
        .save_as(
            &alias,
            true,
            save_metadata("test"),
            mpsc::unbounded_channel().0,
        )
        .await
        .unwrap();
    assert_eq!(script.path(), Some(path.as_path()));
    assert!(same_file::is_same_file(&path, &alias).unwrap());
    assert!(
        load_script(&path)
            .await
            .actions()
            .node_by_label("edited")
            .is_some()
    );
}

#[tokio::test]
async fn snapshot_keeps_edits_and_reads_large_attachments_across_saves() {
    use std::{io::Read as _, time::Instant};

    const SIZE: u64 = 100 * 1024 * 1024;
    let directory = tempfile::tempdir().unwrap();
    let path = directory.path().join("original.actiona");
    let mut document = create_script(&path);
    let database = Database::open_read_write(&path).unwrap();
    let id = database
        .write_attachment(io::repeat(42).take(SIZE), None::<&fn(u64)>)
        .unwrap();
    let hidden = database
        .write_attachment(&b"unreferenced"[..], None::<&fn(u64)>)
        .unwrap();
    document["content"]["attachments"] = json!({
        (id.to_string()): {"name": "large", "filename": null, "kind": "Raw"}
    });
    database.set_document(&document).unwrap();
    drop(database);
    let mut script = load_script(&path).await;
    let mut edits = script.actions().clone();
    append_labeled_action(&mut edits, "before run");
    let expected = serde_json::to_value(&edits).unwrap();
    let start = Instant::now();
    let snapshot = script.execution_snapshot(edits).unwrap();
    let (bytes, resources) = snapshot.encode().unwrap();
    eprintln!(
        "100 MiB snapshot: {} bytes in {:?}",
        bytes.len(),
        start.elapsed()
    );
    assert!(bytes.len() < 16 * 1024);
    append_labeled_action(script.actions_mut(), "after run");
    script
        .save(save_metadata("saved"), mpsc::unbounded_channel().0)
        .await
        .unwrap();
    let content = ScriptContent::decode_snapshot(&bytes).unwrap();
    assert_eq!(serde_json::to_value(&content.actions).unwrap(), expected);
    assert_eq!(content.attachments[&id].name, "large");
    assert!(matches!(
        resources.chunk(hidden, 0),
        Err(Error::UnknownAttachment(_))
    ));
    assert_eq!(resources.chunk(id, 0).unwrap().unwrap()[0], 42);
    // Unix allows replacing an open file. Windows may deny the rename until
    // SQLite closes its handle.
    #[cfg(unix)]
    {
        let replacement = directory.path().join("replacement.actiona");
        create_script(&replacement);
        fs::rename(replacement, &path).unwrap();
    }
    let mut length = 0;
    for index in 0.. {
        let Some(chunk) = resources.chunk(id, index).unwrap() else {
            break;
        };
        assert!(chunk.iter().all(|byte| *byte == 42));
        length += chunk.len() as u64;
    }
    assert_eq!(length, SIZE);
}
