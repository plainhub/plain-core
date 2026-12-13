use plain_graphql::Request;
use plain_rs::infrastructure::protocols::graphql::events::EVENTS;
use plain_rs::infrastructure::protocols::graphql::events::EventSpec;

pub(crate) fn spec(request: &Request) -> Result<&'static EventSpec, String> {
    use plain_graphql::parser::{parse_query, types::OperationType};
    let document = parse_query(&request.query).map_err(|error| error.to_string())?;
    let operations = document
        .operations
        .iter()
        .filter(|(name, _)| {
            request
                .operation_name
                .as_deref()
                .is_none_or(|selected| name.is_some_and(|name| name.as_str() == selected))
        })
        .collect::<Vec<_>>();
    if operations.len() != 1 || operations[0].1.node.ty != OperationType::Subscription {
        return Err("Subscription document required".into());
    }
    let names = plain_rs::infrastructure::protocols::graphql::messages::root_fields(
        &document,
        &operations[0].1.node,
    );
    if names.len() != 1 {
        return Err("Subscription requires one root field".into());
    }
    EVENTS
        .iter()
        .chain([
            &super::files::SPEC,
            &super::hardware_sharing::SPEC,
            &super::terminal::SPEC,
        ])
        .find(|spec| names.iter().any(|(_, name)| *name == spec.field))
        .ok_or_else(|| "Unknown subscription field".into())
}
