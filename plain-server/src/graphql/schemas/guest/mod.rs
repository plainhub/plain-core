mod query;

use crate::server::ServerState;
use plain_graphql::{EmptyMutation, EmptySubscription, Schema};
use query::Query;

struct Guest {
    state: ServerState,
    id: String,
}

fn schema_builder() -> plain_graphql::SchemaBuilder<Query, EmptyMutation, EmptySubscription> {
    Schema::build(Query, EmptyMutation, EmptySubscription)
        .limit_depth(GUEST_MAX_DEPTH)
        .limit_complexity(GUEST_MAX_COMPLEXITY)
        .limit_directives(GUEST_MAX_DIRECTIVES)
        .limit_aliases(GUEST_MAX_ALIASES)
}

/// Guest share queries are shallow (`sharedInfo { entries { ... } }`); these
/// bounds stop alias/directive amplification and nesting abuse from share links.
const GUEST_MAX_DEPTH: usize = 8;
const GUEST_MAX_COMPLEXITY: usize = 128;
const GUEST_MAX_DIRECTIVES: usize = 16;
const GUEST_MAX_ALIASES: usize = 16;

pub(crate) fn schema(
    state: ServerState,
    id: String,
) -> Schema<Query, EmptyMutation, EmptySubscription> {
    schema_builder().data(Guest { state, id }).finish()
}

#[cfg(test)]
#[path = "../../../../../tests/plain-server/unit/graphql/schemas/guest/mod.rs"]
mod tests;
