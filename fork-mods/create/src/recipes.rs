//! Create's own recipe types. The game keeps their JSON (`recipes_of_type`) and never matches them:
//! each machine reads the recipes of its type and matches them in the mod.

/// Every recipe type (and serializer, of the same name) Create's data uses.
pub const TYPES: [&str; 16] = [
    "create:pressing",
    "create:mixing",
    "create:milling",
    "create:crushing",
    "create:splashing",
    "create:haunting",
    "create:compacting",
    "create:cutting",
    "create:deploying",
    "create:filling",
    "create:emptying",
    "create:item_application",
    "create:sandpaper_polishing",
    "create:mechanical_crafting",
    "create:sequenced_assembly",
    "create:manual_application",
];

/// Declare the types and their object-preserving serializers.
pub fn register(registrar: &mut dyn mod_api::Registrar) {
    for kind in TYPES {
        registrar.register_recipe_type(kind);
        registrar.register_raw_recipe_serializer(kind, kind);
    }
}
