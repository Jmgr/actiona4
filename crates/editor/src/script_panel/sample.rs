use action_definition::{
    actions::{
        ActionInstance,
        mouse::{click::Click, scroll::Scroll},
        window::message_box::{MessageBox, MessageBoxButtons},
    },
    scriptable::Scriptable,
    tree::{ActionTree, Error},
};

pub(super) fn build_sample_tree() -> Result<ActionTree, Error> {
    let mut tree = ActionTree::default();
    let root = tree.root();
    let prompt = MessageBox {
        buttons: MessageBoxButtons::YesNoCancel.into(),
        text: Scriptable::new_static("Click the target?").into(),
        ..MessageBox::default()
    };
    let prompt = tree.append_action_instance(ActionInstance::MessageBox(prompt.into()), root)?;
    let yes = tree.get_node(prompt)?.children()[0];
    let click = Click {
        position: Scriptable::new_static(Some(types::point(320, 180))).into(),
        ..Click::default()
    };
    let click = tree.append_action_instance(ActionInstance::Click(click.into()), yes)?;
    tree.set_node_label(click, "click_target")?;
    tree.set_node_comment(click, "Confirm the selection")?;
    let scroll = Scroll {
        amount: Scriptable::new_static(3_i64).into(),
        ..Scroll::default()
    };
    tree.append_action_instance(ActionInstance::Scroll(scroll.into()), root)?;
    Ok(tree)
}
