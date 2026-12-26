//! Edits of a model's environments, and what's deployed in them.

use super::{
    Batch, Deserialize, ElementFields, NodePlace, Workspace, blank_none, copy_environment_name,
    element_in, element_name_problem, environment_name_problem, environments_of,
    new_environment_name, with_all_shown_in_deployment, with_duplicated_environment,
    with_element_fields, with_environment_name, with_hidden_in_deployment, with_instance_of,
    with_moved_deployment, with_new_deployment_node, with_new_environment,
    with_new_infrastructure_node, with_new_instance, without_environment,
};

/// `workspace` with node `id` named `name` and its technology `technology`, where given.
fn named_fields(
    workspace: &Workspace,
    id: &str,
    name: Option<&str>,
    technology: Option<&str>,
) -> Result<Workspace, String> {
    let Some(current) = element_in(workspace, id) else {
        return Ok(workspace.clone());
    };
    if let Some(name) = name
        && let Some(problem) = element_name_problem(workspace, id, name)
    {
        return Err(problem);
    }
    Ok(with_element_fields(
        workspace,
        id,
        &ElementFields {
            name: name.map_or(current.fields.name.clone(), |n| n.trim().to_owned()),
            technology: technology
                .map(|t| t.trim().to_owned())
                .filter(|t| !t.is_empty())
                .or(current.fields.technology.clone()),
            ..current.fields
        },
    ))
}

#[derive(Debug, Clone, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct AddEnvironment {
    #[serde(default)]
    pub name: Option<String>,
    #[serde(default, rename = "ref")]
    pub name_ref: Option<String>,
}

#[derive(Debug, Clone, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct RenameEnvironment {
    pub from: String,
    pub to: String,
}

#[derive(Debug, Clone, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct DuplicateEnvironment {
    pub name: String,
    #[serde(default)]
    pub copy_name: Option<String>,
}

#[derive(Debug, Clone, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct DeleteEnvironment {
    pub name: String,
}

#[derive(Debug, Clone, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct AddDeploymentNode {
    #[serde(default, rename = "ref")]
    pub name_ref: Option<String>,
    /// The environment it's at the top of, or else the node it's in.
    #[serde(default)]
    pub environment: Option<String>,
    #[serde(default)]
    pub parent_id: Option<String>,
    #[serde(default)]
    pub name: Option<String>,
    #[serde(default)]
    pub technology: Option<String>,
}

#[derive(Debug, Clone, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct AddInfrastructureNode {
    #[serde(default, rename = "ref")]
    pub name_ref: Option<String>,
    pub node_id: String,
    #[serde(default)]
    pub name: Option<String>,
    #[serde(default)]
    pub technology: Option<String>,
}

#[derive(Debug, Clone, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct AddInstance {
    #[serde(default, rename = "ref")]
    pub name_ref: Option<String>,
    pub node_id: String,
    pub of: String,
}

#[derive(Debug, Clone, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct MoveDeployment {
    pub id: String,
    #[serde(default)]
    pub to: Option<String>,
}

#[derive(Debug, Clone, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct SetInstanceOf {
    pub id: String,
    pub of: String,
}

#[derive(Debug, Clone, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct HideInDeployment {
    pub environment: String,
    #[serde(default)]
    pub element_id: Option<String>,
    #[serde(default)]
    pub source_id: Option<String>,
    #[serde(default)]
    pub destination_id: Option<String>,
}

#[derive(Debug, Clone, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ShowAllInDeployment {
    pub environment: String,
}

impl Batch {
    pub(super) fn add_environment(&mut self, op: &AddEnvironment) -> Result<(), String> {
        let AddEnvironment { name, name_ref } = op;
        let name = blank_none(name.clone()).unwrap_or_else(|| new_environment_name(&self.ws));
        if environments_of(&self.ws).contains(&name) {
            return Err(format!("There’s an environment called {name} already."));
        }
        let (next, node) = with_new_environment(&self.ws, &name);
        self.ws = next;
        self.messages.push(format!(
            "Added the environment “{name}”, with its first deployment node ({node})."
        ));
        self.name(name_ref.as_ref(), node);
        Ok(())
    }

    pub(super) fn rename_environment(&mut self, op: &RenameEnvironment) -> Result<(), String> {
        let RenameEnvironment { from, to } = op;
        if !environments_of(&self.ws).contains(from) {
            return Err(format!("There's no environment “{from}”."));
        }
        if let Some(problem) = environment_name_problem(&self.ws, from, to) {
            return Err(problem);
        }
        self.ws = with_environment_name(&self.ws, from, to);
        self.messages
            .push(format!("Renamed the environment “{from}” “{}”.", to.trim()));
        Ok(())
    }

    pub(super) fn duplicate_environment(
        &mut self,
        op: &DuplicateEnvironment,
    ) -> Result<(), String> {
        let DuplicateEnvironment { name, copy_name } = op;
        if !environments_of(&self.ws).contains(name) {
            return Err(format!("There's no environment “{name}”."));
        }
        let copy =
            blank_none(copy_name.clone()).unwrap_or_else(|| copy_environment_name(&self.ws, name));
        if let Some(problem) = environment_name_problem(&self.ws, "", &copy) {
            return Err(problem);
        }
        self.ws = with_duplicated_environment(&self.ws, name, &copy);
        self.messages
            .push(format!("Copied the environment “{name}” as “{copy}”."));
        Ok(())
    }

    pub(super) fn delete_environment(&mut self, op: &DeleteEnvironment) -> Result<(), String> {
        let DeleteEnvironment { name } = op;
        if !environments_of(&self.ws).contains(name) {
            return Err(format!("There's no environment “{name}”."));
        }
        let deleted = without_environment(&self.ws, name);
        self.messages.push(deleted.summary());
        self.ws = deleted.workspace;
        Ok(())
    }

    pub(super) fn add_deployment_node(&mut self, op: &AddDeploymentNode) -> Result<(), String> {
        let AddDeploymentNode {
            name_ref,
            environment,
            parent_id,
            name,
            technology,
        } = op;
        let place = match (environment, parent_id) {
            (_, Some(parent)) => NodePlace::Node(self.resolve(parent)?),
            (Some(environment), None) => NodePlace::Environment(environment.trim().to_owned()),
            (None, None) => return Err(
                "Give the environment it's at the top of, or the parent_id of the node it's in."
                    .to_owned(),
            ),
        };
        let (next, id) = with_new_deployment_node(&self.ws, &place)
            .ok_or_else(|| "Its parent_id isn't a deployment node.".to_owned())?;
        self.ws = named_fields(&next, &id, name.as_deref(), technology.as_deref())?;
        self.messages
            .push(format!("Added a deployment node ({id})."));
        self.name(name_ref.as_ref(), id);
        Ok(())
    }

    pub(super) fn add_infrastructure_node(
        &mut self,
        op: &AddInfrastructureNode,
    ) -> Result<(), String> {
        let AddInfrastructureNode {
            name_ref,
            node_id,
            name,
            technology,
        } = op;
        let node = self.resolve(node_id)?;
        let (next, id) = with_new_infrastructure_node(&self.ws, &node)
            .ok_or_else(|| "Its node_id isn't a deployment node.".to_owned())?;
        self.ws = named_fields(&next, &id, name.as_deref(), technology.as_deref())?;
        self.messages
            .push(format!("Added an infrastructure node ({id})."));
        self.name(name_ref.as_ref(), id);
        Ok(())
    }

    pub(super) fn add_instance(&mut self, op: &AddInstance) -> Result<(), String> {
        let AddInstance {
            name_ref,
            node_id,
            of,
        } = op;
        let (node, of) = (self.resolve(node_id)?, self.resolve(of)?);
        let (next, id) = with_new_instance(&self.ws, &node, &of).ok_or_else(|| {
            "Its node_id isn't a deployment node, or what it's of isn't a container or software system.".to_owned()
        })?;
        self.ws = next;
        self.messages.push(format!("Deployed an instance ({id})."));
        self.name(name_ref.as_ref(), id);
        Ok(())
    }

    pub(super) fn move_deployment(&mut self, op: &MoveDeployment) -> Result<(), String> {
        let MoveDeployment { id, to } = op;
        let id = self.resolve(id)?;
        let to = to.as_deref().map(|id| self.resolve(id)).transpose()?;
        let moved = with_moved_deployment(&self.ws, &id, to.as_deref());
        if moved == self.ws {
            return Err("It can't be moved there: only what's deployed moves, onto a deployment node, and a node never into itself.".to_owned());
        }
        self.ws = moved;
        self.messages.push(format!("Moved {id}."));
        Ok(())
    }

    pub(super) fn set_instance_of(&mut self, op: &SetInstanceOf) -> Result<(), String> {
        let SetInstanceOf { id, of } = op;
        let (id, of) = (self.resolve(id)?, self.resolve(of)?);
        let next = with_instance_of(&self.ws, &id, &of);
        if next == self.ws {
            return Err("It must be an instance, and what it's of a container or software system it isn't of already.".to_owned());
        }
        self.ws = next;
        self.messages
            .push(format!("{id} is an instance of {of} now."));
        Ok(())
    }

    pub(super) fn hide_in_deployment(&mut self, op: &HideInDeployment) -> Result<(), String> {
        let HideInDeployment {
            environment,
            element_id,
            source_id,
            destination_id,
        } = op;
        let element = element_id
            .as_deref()
            .map(|id| self.resolve(id))
            .transpose()?;
        let ends = match (source_id, destination_id) {
            (Some(s), Some(d)) => Some((self.resolve(s)?, self.resolve(d)?)),
            (None, None) => None,
            _ => {
                return Err(
                    "A relationship is hidden by both its source_id and destination_id.".to_owned(),
                );
            }
        };
        self.ws = with_hidden_in_deployment(
            &self.ws,
            environment,
            element.as_deref(),
            ends.as_ref().map(|(s, d)| (s.as_str(), d.as_str())),
        );
        self.messages.push(format!(
            "Hid it from the deployment view of “{environment}”."
        ));
        Ok(())
    }

    pub(super) fn show_all_in_deployment(&mut self, op: &ShowAllInDeployment) {
        let ShowAllInDeployment { environment } = op;
        self.ws = with_all_shown_in_deployment(&self.ws, environment);
        self.messages.push(format!(
            "Showed everything on the deployment view of “{environment}”."
        ));
    }
}
