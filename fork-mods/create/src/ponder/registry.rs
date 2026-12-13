//! `PonderSceneRegistrationHelper` / `PonderRegistry`: which scenes each item opens, in order.

use std::cell::OnceCell;

use super::builder::SceneBuilder;
use super::selection::Util;

/// A scene's build function (`PonderStoryBoard.program`).
pub type Build = fn(&mut SceneBuilder<'_>, &Util);

#[derive(Clone, Copy)]
pub struct Story {
    /// `assets/create/ponder/<schematic>.nbt`.
    pub schematic: &'static str,
    pub build: Build,
    /// The storyboard's highlighted tags.
    pub tags: &'static [&'static str],
}

#[derive(Default)]
pub struct Registry {
    entries: Vec<(String, Vec<Story>)>,
}

/// `forComponents(...)`: the items the following story boards belong to.
pub struct Components<'a> {
    registry: &'a mut Registry,
    items: Vec<String>,
}

impl Components<'_> {
    /// `addStoryBoard(schematic, build, tags...)`.
    pub fn add_story_board(self, schematic: &'static str, build: Build, tags: &'static [&'static str]) -> Self {
        for item in &self.items {
            let story = Story { schematic, build, tags };
            match self.registry.entries.iter_mut().find(|(i, _)| i == item) {
                Some((_, list)) => list.push(story),
                None => self.registry.entries.push((item.clone(), vec![story])),
            }
        }
        self
    }
}

/// `create:<id>` for a bare id.
pub fn full_id(id: &str) -> String {
    if id.contains(':') { id.to_string() } else { format!("create:{id}") }
}

impl Registry {
    /// `forComponents`: bare ids are Create's.
    pub fn for_components(&mut self, items: &[&str]) -> Components<'_> {
        Components { items: items.iter().map(|i| full_id(i)).collect(), registry: self }
    }

    pub fn stories(&self, item: &str) -> &[Story] {
        self.entries.iter().find(|(i, _)| i == item).map(|(_, s)| s.as_slice()).unwrap_or(&[])
    }

    pub fn has(&self, item: &str) -> bool {
        !self.stories(item).is_empty()
    }
}

thread_local! {
    static REGISTRY: OnceCell<&'static Registry> = const { OnceCell::new() };
}

/// Every scene, registered by the scene groups on first use.
pub fn get() -> &'static Registry {
    REGISTRY.with(|r| {
        *r.get_or_init(|| {
            let mut reg = Registry::default();
            super::scenes::register_all(&mut reg);
            Box::leak(Box::new(reg))
        })
    })
}
