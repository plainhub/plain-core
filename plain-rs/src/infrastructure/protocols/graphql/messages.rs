use plain_graphql::{Request, Response};
use plain_libs::serde_json::Value;
use serde::{Deserialize, Serialize};
#[derive(Serialize, Deserialize)]
#[serde(tag = "type", rename_all = "snake_case", deny_unknown_fields)]
pub enum ClientMessage {
    Subscribe { id: String, payload: Request },
    Complete { id: String },
    Ping { payload: Option<Value> },
    Pong { payload: Option<Value> },
}
#[derive(Serialize, Deserialize)]
#[serde(tag = "type", rename_all = "snake_case")]
pub enum ServerMessage {
    Next {
        id: String,
        payload: Response,
    },
    Error {
        id: String,
        payload: Vec<plain_graphql::ServerError>,
    },
    Complete {
        id: String,
    },
    Pong {
        payload: Option<Value>,
    },
}

pub fn root_fields<'a>(
    document: &'a plain_graphql::parser::types::ExecutableDocument,
    operation: &'a plain_graphql::parser::types::OperationDefinition,
) -> std::collections::HashSet<(&'a str, &'a str)> {
    use plain_graphql::parser::types::Selection;
    let mut pending = operation
        .selection_set
        .node
        .items
        .iter()
        .collect::<Vec<_>>();
    let mut visited = std::collections::HashSet::new();
    let mut names = std::collections::HashSet::new();
    while let Some(selection) = pending.pop() {
        match &selection.node {
            Selection::Field(field) => {
                names.insert((
                    field.node.response_key().node.as_str(),
                    field.node.name.node.as_str(),
                ));
            }
            Selection::InlineFragment(fragment) => {
                pending.extend(&fragment.node.selection_set.node.items)
            }
            Selection::FragmentSpread(spread) => {
                let name = &spread.node.fragment_name.node;
                if visited.insert(name.clone()) {
                    if let Some(fragment) = document.fragments.get(name) {
                        pending.extend(&fragment.node.selection_set.node.items);
                    }
                }
            }
        }
    }
    names
}
