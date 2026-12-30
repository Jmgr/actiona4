use std::{collections::HashSet, rc::Rc};

use action_definition::{
    actions::{
        ActionDefinition, ActionInstance, CommonParameters, ParameterAvailability, WithDefinition,
    },
    parameters::{Parameter, ParameterKind},
    tree::{ActionTree, Error, NodeId},
};
use serde_json::Value;

use super::{ActionRows, HistoryEdit};
use crate::model_picker::Kind;

#[derive(Clone, Debug, Eq, PartialEq)]
pub struct Targets {
    selected: Rc<[NodeId]>,
    document: u64,
    pub action: &'static str,
}

pub struct ParameterSelection {
    pub targets: Targets,
    pub fields: Vec<FieldValue>,
    pub labels: Rc<[String]>,
    pub warn_removal: bool,
}

pub struct FieldValue {
    pub parameter: &'static Parameter,
    // None means different values. A shared unset value is Some(Value::Null).
    pub value: Option<Value>,
    pub default: Value,
    /// At least one selected action differs from this parameter's effective default.
    pub modified: bool,
    pub disabled: bool,
    pub all_script: bool,
    pub generation_kind: Kind,
    /// Only set for Generate JSON's schema. Any native target requires an object.
    pub schema_requires_object: Option<bool>,
    /// Only fields with a shared target can offer connection-specific suggestions.
    pub model_connection: Option<ai::ConnectionTarget>,
}

impl FieldValue {
    pub(crate) fn for_input(action: &ActionInstance) -> Vec<Self> {
        let mut fields =
            Self::for_definition(action.definition(), true).expect("serializable defaults");
        Self::populate(&mut fields, action, true).expect("serializable input");
        fields
    }

    fn for_definition(definition: &ActionDefinition, input: bool) -> Option<Vec<Self>> {
        let defaults = serde_json::to_value((definition.create_instance)()).ok()?;
        let timeout = if input {
            &CommonParameters::INPUT_TIMEOUT_PARAMETER
        } else if definition
            .parameters
            .iter()
            .any(|p| matches!(p.kind, ParameterKind::ActionList(_)))
        {
            &CommonParameters::GROUP_TIMEOUT_PARAMETER
        } else {
            &CommonParameters::TIMEOUT_PARAMETER
        };
        let fields: Vec<_> = definition
            .parameters
            .iter()
            .filter(|p| {
                p.id != "timeout" && (!input || !matches!(p.kind, ParameterKind::ActionList(_)))
            })
            .chain(
                (!input)
                    .then_some([
                        &CommonParameters::PAUSE_BEFORE_PARAMETER,
                        &CommonParameters::PAUSE_AFTER_PARAMETER,
                    ])
                    .into_iter()
                    .flatten(),
            )
            .chain(definition.supports_timeout.then_some(timeout))
            .map(|parameter| Self {
                parameter,
                value: None,
                default: defaults[parameter.id].clone(),
                modified: false,
                disabled: false,
                all_script: parameter.scriptable,
                generation_kind: Kind::Text,
                schema_requires_object: None,
                model_connection: None,
            })
            .collect();
        Some(fields)
    }

    fn populate(fields: &mut [Self], action: &ActionInstance, first: bool) -> Option<()> {
        let disabled = action.disabled_parameters();
        let model_connection = match action {
            ActionInstance::GenerateText(text) => Some(text.connection.value()),
            ActionInstance::GenerateImage(image) => Some(image.connection.value()),
            ActionInstance::GenerateJson(json) => Some(json.connection.value()),
            ActionInstance::GenerateNumber(number) => Some(number.connection.value()),
            _ => None,
        };
        // Serialize once per action, independent of how many fields it has.
        let values = serde_json::to_value(action).ok()?;
        for field in fields {
            let key = field.parameter.id;
            if let ActionInstance::GenerateJson(json) = action
                && key == json.schema.name()
            {
                *field.schema_requires_object.get_or_insert(false) |= *json.native_schema;
            }
            if matches!(action, ActionInstance::GenerateImage(_)) {
                field.generation_kind = Kind::Image;
            }
            if let Some(target) = model_connection
                && (key == "model"
                    || (field.generation_kind == Kind::Image && matches!(key, "size" | "quality")))
            {
                if first {
                    field.model_connection = Some(target.clone());
                } else if field.model_connection.as_ref() != Some(target) {
                    field.model_connection = None;
                }
            }
            field.disabled |= disabled.contains(&key);
            let value = &values[key]; // serde omits unset timing fields
            field.all_script &= value["mode"] == "script";
            if !field.modified {
                field.modified = !field.is_default(value);
            }
            if first {
                field.value = Some(value.clone());
            } else if field.value.as_ref() != Some(value) {
                field.value = None;
            }
        }
        Some(())
    }

    fn is_default(&self, value: &Value) -> bool {
        if *value == self.default {
            return true;
        }
        let Some(default_value) = self.parameter.default_value else {
            return false;
        };
        // A script may produce the default, but it is still a user-defined expression.
        if self.parameter.scriptable {
            value
                .get("value")
                .is_some_and(|literal| *literal == (default_value.literal)())
        } else {
            *value == (default_value.literal)()
        }
    }
}

fn read(tree: &ActionTree, id: NodeId, key: &str) -> Result<Value, Error> {
    let duration = match key {
        "timeout" => tree.timeout(id)?,
        "pause_before" => tree.pause_before(id)?,
        "pause_after" => tree.pause_after(id)?,
        _ => return tree.action_parameter(id, key),
    };
    Ok(serde_json::json!(duration))
}

fn write(tree: &mut ActionTree, id: NodeId, key: &str, value: &Value) -> Result<(), Error> {
    let duration = || {
        serde_json::from_value(value.clone())
            .map_err(|error| Error::ParameterSerialization(error.to_string()))
    };
    match key {
        "timeout" => tree.set_timeout(id, duration()?),
        "pause_before" => tree.set_pause_before(id, duration()?),
        "pause_after" => tree.set_pause_after(id, duration()?),
        _ => tree.set_action_parameter(id, key, value.clone()),
    }
}

fn match_inputs(old: &Value, new: &Value) -> Vec<Option<usize>> {
    let mut available = old
        .as_array()
        .into_iter()
        .flatten()
        .map(Some)
        .collect::<Vec<_>>();
    new.as_array()
        .into_iter()
        .flatten()
        .map(|input| {
            let index = available.iter().position(|v| *v == Some(input))?;
            available[index] = None;
            Some(index)
        })
        .collect()
}

impl ActionRows {
    pub(in crate::script_panel) const fn selection(&self) -> &HashSet<NodeId> {
        &self.selected
    }

    pub(in crate::script_panel) fn only_branches_selected(&self) -> bool {
        !self.selected.is_empty()
            && self
                .selected
                .iter()
                .all(|&id| self.tree.get_node(id).is_ok_and(|node| node.is_branch()))
    }

    pub(in crate::script_panel) fn parameters(&self) -> Option<ParameterSelection> {
        // Use the actual selection, including nested selected actions. Clipboard operations
        // instead prune descendants and expand branches.
        let mut ids: Vec<_> = self.selected.iter().copied().collect();
        ids.sort_unstable_by_key(|&id| self.tree.node_row(id).ok());
        let definition = self.tree.definition(*ids.first()?).ok()??;
        let mut fields = FieldValue::for_definition(definition, false)?;
        let mut populated = false;
        for (index, &id) in ids.iter().enumerate() {
            let node = self.tree.get_node(id).ok()?;
            let action = node.payload().try_as_action_ref()?;
            if action.definition().id != definition.id {
                return None;
            }
            FieldValue::populate(&mut fields, action, index == 0)?;
            populated |= node.children().iter().any(|&child| {
                self.tree
                    .get_node(child)
                    .is_ok_and(|branch| branch.has_children())
            });
        }
        let labels = if fields
            .iter()
            .any(|field| matches!(field.parameter.kind, ParameterKind::Label(_)))
        {
            self.tree
                .rows()
                .iter()
                .filter_map(|&id| Some(self.tree.get_node(id).ok()?.label()?.to_owned()))
                .collect()
        } else {
            Rc::default()
        };
        Some(ParameterSelection {
            targets: Targets {
                selected: ids.into(),
                action: definition.id,
                document: self.document,
            },
            fields,
            labels,
            warn_removal: populated && !self.history.enabled(),
        })
    }

    #[cfg(test)]
    pub(in crate::script_panel) fn edit_parameter(
        &mut self,
        targets: &Targets,
        key: &'static str,
        value: &Value,
        origins: Option<&[Option<usize>]>,
    ) -> Result<bool, Error> {
        self.edit_parameters(targets, &[(key, value)], origins)
    }

    pub(in crate::script_panel) fn edit_parameters(
        &mut self,
        targets: &Targets,
        edits: &[(&'static str, &Value)],
        origins: Option<&[Option<usize>]>,
    ) -> Result<bool, Error> {
        if self.document != targets.document
            || self.selected.len() != targets.selected.len()
            || targets
                .selected
                .iter()
                .any(|id| !self.selected.contains(id))
        {
            return Ok(false);
        }
        self.edit_tree(|_, tree| {
            let mut changed = false;
            // Editing a parent's branches may remove a selected descendant.
            for &id in targets.selected.iter().rev() {
                for &(key, value) in edits {
                    let action = tree
                        .get_node(id)?
                        .payload()
                        .try_as_action_ref()
                        .ok_or(Error::NotAnAction(id))?;
                    if action.definition().id != targets.action
                        || action.disabled_parameters().contains(&key)
                    {
                        return Err(Error::UnknownParameter(key.to_owned()));
                    }
                    // Mixed wait lists have no shared row identities. Match each target
                    // independently, consuming identical inputs in their original order.
                    let matched;
                    let origins = if origins.is_none()
                        && key == "inputs"
                        && matches!(action, ActionInstance::Or(_))
                    {
                        let old = read(tree, id, key)?;
                        if old == *value {
                            continue;
                        }
                        matched = match_inputs(&old, value);
                        Some(matched.as_slice())
                    } else {
                        origins
                    };
                    if let Some(origins) = origins {
                        tree.set_named_branches(id, key, value.clone(), origins)?;
                        changed = true;
                    } else if read(tree, id, key)? != *value {
                        write(tree, id, key, value)?;
                        changed = true;
                    }
                }
            }
            Ok(changed.then_some(((), HistoryEdit::EditParameter)))
        })?;
        Ok(true)
    }
}

#[cfg(test)]
mod tests {
    use action_definition::actions::{
        Click, ForEach, GenerateImage, GenerateJson, GenerateNumber, GenerateText, RandomBranch,
        Switch, Wait,
    };
    use serde_json::json;

    use super::*;
    use crate::script_panel::sample::build_sample_tree;

    #[test]
    fn model_suggestions_follow_the_shared_connection_including_nested_inputs() {
        let mut tree = ActionTree::default();
        let a = tree
            .append_new_action(&GenerateText::DEFINITION, tree.root())
            .unwrap();
        let b = tree
            .append_new_action(&GenerateText::DEFINITION, tree.root())
            .unwrap();
        let connection = json!({"provider":"gemini", "connection":{"named":"Work"}});
        write(&mut tree, a, "connection", &connection).unwrap();
        let model_target = |fields: Vec<FieldValue>| {
            fields
                .into_iter()
                .find(|f| f.parameter.id == "model")
                .unwrap()
                .model_connection
        };
        let action = tree
            .get_node(a)
            .unwrap()
            .payload()
            .try_as_action_ref()
            .unwrap();
        assert_eq!(
            json!(model_target(FieldValue::for_input(action))),
            connection
        );
        let mut rows = ActionRows::new(tree, &[]);
        rows.selected = HashSet::from([a, b]);
        let selection = rows.parameters().unwrap();
        assert!(model_target(selection.fields).is_none());
        rows.edit_parameter(&selection.targets, "connection", &connection, None)
            .unwrap();
        assert_eq!(
            json!(model_target(rows.parameters().unwrap().fields)),
            connection
        );
    }

    #[test]
    fn generation_actions_use_the_same_model_picker_for_wait_inputs() {
        for action in [
            ActionInstance::GenerateNumber(GenerateNumber::default().into()),
            ActionInstance::GenerateJson(GenerateJson::default().into()),
            ActionInstance::GenerateImage(GenerateImage::default().into()),
        ] {
            let fields = FieldValue::for_input(&action);
            let model = fields.iter().find(|f| f.parameter.id == "model").unwrap();
            assert_eq!(
                model.generation_kind == Kind::Image,
                matches!(action, ActionInstance::GenerateImage(_))
            );
            assert_eq!(json!(model.model_connection), json!({"connection":"any"}));
        }
    }

    #[test]
    fn image_controls_follow_provider_and_explicit_size() {
        let mut tree = ActionTree::default();
        let id = tree
            .append_new_action(&GenerateImage::DEFINITION, tree.root())
            .unwrap();
        let mut rows = ActionRows::new(tree, &[]);
        rows.selected = HashSet::from([id]);
        let targets = rows.parameters().unwrap().targets;
        let field = |rows: &ActionRows, name: &str| {
            rows.parameters()
                .unwrap()
                .fields
                .into_iter()
                .find(|f| f.parameter.id == name)
                .unwrap()
        };
        let openai = json!({"provider":"openai","connection":{"named":"Work"}});
        rows.edit_parameter(&targets, "connection", &openai, None)
            .unwrap();
        assert_eq!(json!(field(&rows, "size").model_connection), openai);
        assert!(!field(&rows, "aspect_ratio").disabled);
        rows.edit_parameter(
            &targets,
            "size",
            &json!({"mode":"static","value":"1536x1024"}),
            None,
        )
        .unwrap();
        assert!(field(&rows, "aspect_ratio").disabled);
        assert!(!field(&rows, "quality").disabled);
        let gemini = json!({"provider":"gemini","connection":{"named":"Work"}});
        rows.edit_parameter(&targets, "connection", &gemini, None)
            .unwrap();
        assert_eq!(json!(field(&rows, "quality").model_connection), gemini);
        assert!(field(&rows, "quality").disabled);
        assert!(!field(&rows, "aspect_ratio").disabled);
    }

    #[test]
    fn native_output_requires_a_schema_and_can_be_turned_off_after_clearing_it() {
        let mut tree = ActionTree::default();
        let id = tree
            .append_new_action(&GenerateJson::DEFINITION, tree.root())
            .unwrap();
        let mut rows = ActionRows::new(tree, &[]);
        rows.selected = HashSet::from([id]);
        let disabled = |rows: &ActionRows| {
            rows.parameters()
                .unwrap()
                .fields
                .into_iter()
                .find(|f| f.parameter.id == "native_schema")
                .unwrap()
                .disabled
        };
        let targets = rows.parameters().unwrap().targets;
        assert!(disabled(&rows));
        let schema = json!({"mode":"static","value":"{}"});
        rows.edit_parameter(&targets, "schema", &schema, None)
            .unwrap();
        assert!(!disabled(&rows));
        rows.edit_parameter(&targets, "native_schema", &json!(true), None)
            .unwrap();
        let empty = json!({"mode":"static","value":null});
        rows.edit_parameter(&targets, "schema", &empty, None)
            .unwrap();
        assert!(!disabled(&rows));
        rows.edit_parameter(&targets, "native_schema", &json!(false), None)
            .unwrap();
        assert!(disabled(&rows));
        rows.edit_parameter(
            &targets,
            "schema",
            &json!({"mode":"script","source":"vars.schema"}),
            None,
        )
        .unwrap();
        assert!(!disabled(&rows));
    }

    #[test]
    fn choosing_a_connection_and_model_is_one_undo_step() {
        let mut tree = ActionTree::default();
        let id = tree
            .append_new_action(&GenerateText::DEFINITION, tree.root())
            .unwrap();
        let mut rows = ActionRows::new(tree, &[]);
        rows.selected = HashSet::from([id]);
        let selection = rows.parameters().unwrap();
        let connection = json!({"provider":"gemini", "connection":{"named":"Work"}});
        let model = json!({"mode":"static","value":"sample"});
        rows.edit_parameters(
            &selection.targets,
            &[("connection", &connection), ("model", &model)],
            None,
        )
        .unwrap();
        assert_eq!(read(&rows.tree, id, "connection").unwrap(), connection);
        assert_eq!(read(&rows.tree, id, "model").unwrap(), model);
        assert!(rows.restore_history(false));
        assert_eq!(
            read(&rows.tree, id, "connection").unwrap(),
            json!({"connection":"any"})
        );
        assert_eq!(
            read(&rows.tree, id, "model").unwrap(),
            json!({"mode":"static","value":null})
        );
        assert!(!rows.can_undo());
    }

    #[test]
    fn bulk_array_replacement_undo_restores_each_original_mode() {
        let mut tree = ActionTree::default();
        let mut add = |value| {
            let id = tree
                .append_new_action(&ForEach::DEFINITION, tree.root())
                .unwrap();
            tree.set_action_parameter(id, "array", value).unwrap();
            id
        };
        let list = json!({"mode":"static","value":[{"type":"null"}]});
        let expression = json!({"mode":"script","source":"vars.items"});
        let a = add(list.clone());
        let b = add(expression.clone());
        let mut rows = ActionRows::new(tree, &[]);
        rows.selected = HashSet::from([a, b]);
        let before = rows.parameters().unwrap();
        assert!(before.fields[0].value.is_none());
        for replacement in [
            json!({"mode":"static","value":[]}),
            json!({"mode":"script","source":"vars.shared"}),
        ] {
            rows.edit_parameter(&before.targets, "array", &replacement, None)
                .unwrap();
            for id in [a, b] {
                assert_eq!(read(&rows.tree, id, "array").unwrap(), replacement);
            }
            assert!(rows.restore_history(false));
            assert_eq!(read(&rows.tree, a, "array").unwrap(), list);
            assert_eq!(read(&rows.tree, b, "array").unwrap(), expression);
            assert!(!rows.can_undo());
        }
    }

    #[test]
    fn mixed_branch_lists_keep_matching_children_and_undo_together() {
        let mut tree = ActionTree::default();
        let mut add = |names, index: usize| {
            let id = tree
                .append_new_action(&RandomBranch::DEFINITION, tree.root())
                .unwrap();
            tree.set_action_parameter(id, "branches", names).unwrap();
            let branch = tree.get_node(id).unwrap().children()[index];
            let child = tree.append_new_action(&Click::DEFINITION, branch).unwrap();
            (id, branch, child)
        };
        let a = add(json!(["a", "keep"]), 1);
        let b = add(json!(["keep", "b"]), 0);
        let mut rows = ActionRows::new(tree, &[]);
        rows.selected = HashSet::from([a.0, b.0]);
        let before = rows.parameters().unwrap();
        assert!(before.fields[0].value.is_none());
        rows.edit_parameter(&before.targets, "branches", &json!(["new", "keep"]), None)
            .unwrap();
        for (id, branch, child) in [a, b] {
            assert_eq!(rows.tree.get_node(id).unwrap().children()[1], branch);
            assert_eq!(rows.tree.get_node(branch).unwrap().children(), [child]);
        }
        assert!(rows.restore_history(false));
        assert_eq!(
            read(&rows.tree, a.0, "branches").unwrap(),
            json!(["a", "keep"])
        );
        assert_eq!(
            read(&rows.tree, b.0, "branches").unwrap(),
            json!(["keep", "b"])
        );
        assert!(!rows.can_undo());
    }

    #[test]
    fn mixed_wait_groups_match_identical_inputs_once_per_handler() {
        use action_definition::actions::{Or, WaitUntil};
        let mut tree = ActionTree::default();
        let wait = (Wait::DEFINITION.create_instance)();
        let different = (WaitUntil::DEFINITION.create_instance)();
        let targets = [0, 1].map(|index| {
            let id = tree
                .append_new_action(&Or::DEFINITION, tree.root())
                .unwrap();
            let mut list = vec![wait.clone(), wait.clone()];
            list.insert(index, different.clone());
            tree.set_action_parameter(id, "inputs", json!(list))
                .unwrap();
            let mut original = tree.get_node(id).unwrap().children().to_vec();
            let removed = original.remove(index);
            let old = tree.append_new_action(&Click::DEFINITION, removed).unwrap();
            let kept = tree
                .append_new_action(&Click::DEFINITION, original[1])
                .unwrap();
            (id, removed, old, [original[0], original[1]], kept)
        });
        let mut rows = ActionRows::new(tree, &[]);
        rows.selected = targets.map(|target| target.0).into();
        let before = rows.parameters().unwrap();
        assert!(before.fields[0].value.is_none());
        let replacement = json!([wait, wait, wait]);
        rows.edit_parameter(&before.targets, "inputs", &replacement, None)
            .unwrap();
        for (id, removed, old, original, kept) in targets {
            let branches = rows.tree.get_node(id).unwrap().children();
            assert_eq!(branches.len(), 3);
            assert_eq!(branches[..2], original);
            assert_eq!(rows.tree.get_node(branches[1]).unwrap().children(), [kept]);
            assert!(!rows.tree.get_node(branches[2]).unwrap().has_children());
            assert!(rows.tree.get_node(removed).is_err());
            assert!(rows.tree.get_node(old).is_err());
        }
        assert!(rows.restore_history(false));
        for (_, removed, old, _, _) in targets {
            assert_eq!(rows.tree.get_node(removed).unwrap().children(), [old]);
        }
        assert!(!rows.can_undo());
    }

    #[test]
    fn wait_handlers_follow_moves_and_timeout_survives_until_the_last_deadline_is_removed() {
        use std::time::Duration;

        use action_definition::actions::{Or, WithCommonParameters as _};
        let mut tree = ActionTree::default();
        let id = tree
            .append_new_action(&Or::DEFINITION, tree.root())
            .unwrap();
        let wait = (Wait::DEFINITION.create_instance)();
        let mut timed = wait.clone();
        let deadline = Some(Duration::from_secs(3).into());
        timed.set_timeout(deadline);
        tree.set_action_parameter(id, "inputs", json!([timed, wait]))
            .unwrap();
        let [first, second, timeout] = *tree.get_node(id).unwrap().children() else {
            panic!()
        };
        let child = tree.append_new_action(&Click::DEFINITION, first).unwrap();
        let handler = tree.append_new_action(&Click::DEFINITION, timeout).unwrap();
        tree.set_timeout(id, deadline).unwrap();
        tree.set_named_branches(id, "inputs", json!([wait, timed]), &[Some(1), Some(0)])
            .unwrap();
        assert_eq!(
            tree.get_node(id).unwrap().children(),
            [second, first, timeout]
        );
        tree.set_timeout(id, None).unwrap();
        assert_eq!(tree.get_node(timeout).unwrap().children(), [handler]);
        tree.set_named_branches(id, "inputs", json!([wait, wait]), &[Some(0), Some(1)])
            .unwrap();
        assert_eq!(tree.get_node(id).unwrap().children(), [second, first]);
        assert_eq!(tree.get_node(first).unwrap().children(), [child]);
        assert!(tree.get_node(handler).is_err());
    }

    #[test]
    fn mixed_switch_cases_match_by_name_and_restore_deleted_branches_on_undo() {
        let mut tree = ActionTree::default();
        let actions = ["1", "2"].map(|value| {
            let id = tree
                .append_new_action(&Switch::DEFINITION, tree.root())
                .unwrap();
            let cases = json!([{"name":"old","value":"0"},{"name":"keep","value":value}]);
            tree.set_action_parameter(id, "cases", cases).unwrap();
            let children = tree.get_node(id).unwrap().children();
            let (default, old, keep) = (children[0], children[1], children[2]);
            let removed = tree.append_new_action(&Click::DEFINITION, old).unwrap();
            let retained = tree.append_new_action(&Click::DEFINITION, keep).unwrap();
            (id, default, old, keep, removed, retained)
        });
        let mut rows = ActionRows::new(tree, &[]);
        rows.selected = actions.map(|a| a.0).into();
        let before = rows.parameters().unwrap();
        assert!(
            before
                .fields
                .iter()
                .find(|f| f.parameter.id == "cases")
                .unwrap()
                .value
                .is_none()
        );
        let cases = json!([{"name":"keep","value":"vars.newValue"}]);
        rows.edit_parameter(&before.targets, "cases", &cases, None)
            .unwrap();
        for (id, default, _, keep, removed, retained) in actions {
            assert_eq!(read(&rows.tree, id, "cases").unwrap(), cases);
            assert_eq!(rows.tree.get_node(id).unwrap().children(), [default, keep]);
            assert_eq!(rows.tree.get_node(keep).unwrap().children(), [retained]);
            assert!(rows.tree.get_node(removed).is_err());
        }
        assert!(rows.restore_history(false));
        for (id, default, old, keep, removed, _) in actions {
            assert_eq!(
                rows.tree.get_node(id).unwrap().children(),
                [default, old, keep]
            );
            assert_eq!(rows.tree.get_node(old).unwrap().children(), [removed]);
        }
        assert!(!rows.can_undo());
    }

    #[test]
    fn mixed_values_commit_once_and_reject_stale_targets() {
        let mut tree = ActionTree::default();
        let a = tree
            .append_new_action(&Click::DEFINITION, tree.root())
            .unwrap();
        let b = tree
            .append_new_action(&Click::DEFINITION, tree.root())
            .unwrap();
        let wait = tree
            .append_new_action(&Wait::DEFINITION, tree.root())
            .unwrap();
        let old = json!({"mode":"script","source":"n+1"});
        tree.set_action_parameter(a, "amount", old.clone()).unwrap();
        tree.set_action_parameter(b, "button", json!({"mode":"static","value":"right"}))
            .unwrap();
        let mut rows = ActionRows::new(tree, &[]);
        assert!(rows.parameters().is_none());
        rows.selected = HashSet::from([a, wait]);
        assert!(rows.parameters().is_none());
        rows.selected = HashSet::from([a, b]);
        let selection = rows.parameters().unwrap();
        let field = |key| {
            selection
                .fields
                .iter()
                .find(|f| f.parameter.id == key)
                .unwrap()
        };
        assert!(field("amount").value.is_none());
        assert!(field("button").value.is_none());
        assert_eq!(
            field("position").value,
            Some(json!({"mode":"static","value":null}))
        );
        assert_eq!(
            selection
                .fields
                .iter()
                .filter(|f| f.parameter.id == "timeout")
                .count(),
            1
        );
        let value = json!({"mode":"static","value":3});
        let targets = &selection.targets;
        assert!(
            rows.edit_parameter(targets, "amount", &value, None)
                .unwrap()
        );
        assert!(
            rows.edit_parameter(targets, "amount", &value, None)
                .unwrap()
        );
        assert_eq!(rows.revision(), 1);
        for id in [a, b] {
            assert_eq!(read(&rows.tree, id, "amount").unwrap(), value);
        }
        assert_eq!(read(&rows.tree, b, "button").unwrap()["value"], "right");
        assert!(rows.restore_history(false));
        assert_eq!(read(&rows.tree, a, "amount").unwrap(), old);
        assert!(read(&rows.tree, b, "amount").unwrap()["value"].is_null());
        assert!(!rows.can_undo());
        assert!(rows.restore_history(true));
        rows.selected.remove(&a);
        assert!(!rows.edit_parameter(targets, "amount", &old, None).unwrap());
        rows.replace_tree(rows.snapshot());
        rows.selected = HashSet::from([a, b]);
        assert!(!rows.edit_parameter(targets, "amount", &old, None).unwrap());
    }

    #[test]
    fn modified_fields_compare_each_action_with_the_effective_default() {
        let mut tree = ActionTree::default();
        let a = tree
            .append_new_action(&Click::DEFINITION, tree.root())
            .unwrap();
        let b = tree
            .append_new_action(&Click::DEFINITION, tree.root())
            .unwrap();
        tree.set_action_parameter(a, "amount", json!({"mode":"static","value":1}))
            .unwrap();
        tree.set_action_parameter(b, "interval", json!({"mode":"static","value":"0s"}))
            .unwrap();
        let mut rows = ActionRows::new(tree, &[]);
        rows.selected = HashSet::from([a, b]);
        let modified = |rows: &ActionRows| {
            rows.parameters()
                .unwrap()
                .fields
                .into_iter()
                .filter(|field| field.modified)
                .map(|field| field.parameter.id)
                .collect::<Vec<_>>()
        };
        let selection = rows.parameters().unwrap();
        assert!(modified(&rows).is_empty());
        rows.edit_parameter(
            &selection.targets,
            "amount",
            &json!({"mode":"script","source":"1"}),
            None,
        )
        .unwrap();
        assert_eq!(modified(&rows), ["amount"]);
        rows.edit_parameter(&selection.targets, "pause_after", &json!("2s"), None)
            .unwrap();
        assert_eq!(modified(&rows), ["amount", "pause_after"]);
        assert!(rows.restore_history(false));
        assert_eq!(modified(&rows), ["amount"]);
        assert!(rows.restore_history(false));
        assert!(modified(&rows).is_empty());
        rows.tree
            .set_action_parameter(b, "amount", json!({"mode":"static","value":2}))
            .unwrap();
        assert_eq!(modified(&rows), ["amount"]);
    }

    #[test]
    fn branch_edits_restore_children_and_recompute_availability() {
        let mut rows = ActionRows::new(build_sample_tree().unwrap(), &[]);
        assert!(!rows.only_branches_selected());
        rows.select(1, false, false);
        assert!(rows.parameters().is_none());
        assert!(rows.only_branches_selected());
        rows.select_all();
        assert!(rows.only_branches_selected());
        rows.select(0, false, false);
        assert!(!rows.only_branches_selected());
        let before = rows.parameters().unwrap();
        let disabled = |data: &ParameterSelection, key| {
            data.fields
                .iter()
                .find(|f| f.parameter.id == key)
                .unwrap()
                .disabled
        };
        assert!(disabled(&before, "ok_label"));
        let click = rows.tree.node_by_label("click_target").unwrap();
        rows.edit_parameter(&before.targets, "buttons", &json!("ok"), None)
            .unwrap();
        let after = rows.parameters().unwrap();
        assert!(!disabled(&after, "ok_label"));
        assert!(disabled(&after, "yes_label"));
        assert!(rows.tree.get_node(click).is_err());
        assert!(rows.restore_history(false));
        assert_eq!(rows.tree.node_by_label("click_target"), Some(click));
        assert!(disabled(&rows.parameters().unwrap(), "ok_label"));
        rows.set_undo_history_limit(0);
        assert!(rows.parameters().unwrap().warn_removal);
    }

    #[test]
    fn timeout_and_pauses_use_their_own_tree_accessors() {
        let mut rows = ActionRows::new(build_sample_tree().unwrap(), &[]);
        rows.select(2, false, false);
        let selection = rows.parameters().unwrap();
        let click = selection.targets.selected[0];
        for key in ["timeout", "pause_before", "pause_after"] {
            rows.edit_parameter(&selection.targets, key, &json!("5s"), None)
                .unwrap();
            assert_eq!(read(&rows.tree, click, key).unwrap(), json!("5s"));
        }
        assert!(rows.tree.get_node(click).unwrap().has_children());
        rows.edit_parameter(&selection.targets, "timeout", &Value::Null, None)
            .unwrap();
        assert!(!rows.tree.get_node(click).unwrap().has_children());
        assert!(rows.restore_history(false));
        assert!(rows.tree.get_node(click).unwrap().has_children());
    }
}
