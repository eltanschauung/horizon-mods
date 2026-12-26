use mod_api::{
    AddPackFindersEvent, Hooks, HostSide, Identifier, PackPosition, PackRegistration, PackType,
    Text,
};

#[derive(Default)]
struct EatingAnimation;

#[mod_api::horizon_mod]
impl Hooks for EatingAnimation {
    fn add_pack_finders(&self, _: HostSide<'_>, event: &mut AddPackFindersEvent<'_>) {
        if event.packs.pack_type() != PackType::ClientResources {
            return;
        }
        let mut frames = PackRegistration::new(
            Identifier::parse("eatinganimation:assets/eatinganimation/resourcepacks/frames")
                .unwrap(),
            PackType::ClientResources,
            Text::literal("Eating Animation"),
        );
        frames.always_active = true;
        frames.position = PackPosition::Bottom;
        if let Err(err) = event.packs.add_pack_finders(frames) {
            eprintln!("Eating Animation could not load its frames: {err:?}");
        }
    }
}
