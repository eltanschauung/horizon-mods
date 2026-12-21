use super::{
    Game,
    classic_tracks::{TRACKS, Track, pages},
};
use horizon_client::{
    Result,
    hud::HudBatch,
    lang,
    mod_list::NativeSettingValue,
    options_ui::{Event, Page},
    text::Text,
    ui,
};
use std::cell::Cell;

thread_local! {static OFFSET: Cell<usize> = const {Cell::new(0)};}

pub fn page(g: &Game<'_>) -> Option<usize> {
    let Page::NativeMod(i) = g.ui.options.page() else {
        return None;
    };
    let row = g.settings.mods.installed.get(i)?;
    (row.id == "classic_music" && row.native.is_some()).then_some(i)
}

#[derive(Clone, Copy)]
pub enum Action {
    Toggle(usize),
    Play(&'static Track),
    Stop(&'static Track),
    Prev,
    Next,
    Done,
}

fn current<'a>(g: &'a Game<'_>) -> Option<&'a str> {
    let id = g.music.current_instance()?;
    let engine = &g.audio.engine;
    engine.is_active(id).then_some(())?;
    Some(engine.instance(id)?.sound.as_ref()?.location.as_str())
}

pub fn step(g: &Game<'_>, forward: bool) {
    let mut previous = 0;
    for range in pages(g.gui_size().1) {
        if range.contains(&OFFSET.get()) {
            OFFSET.set(if !forward {
                previous
            } else if range.end < TRACKS.len() {
                range.end
            } else {
                range.start
            });
            return;
        }
        previous = range.start;
    }
}

pub fn controls(g: &Game<'_>, i: usize, mut draw: Option<&mut HudBatch>) -> Option<Action> {
    let (w, h) = g.gui_size();
    let atlas = &g.gui.atlas;
    let world = g.ui.options.in_world;
    let cx = (w / 2.).floor();
    let (number, range) = pages(h)
        .enumerate()
        .find(|(_, range)| range.contains(&OFFSET.get()))?;
    let (first, end) = (range.start, range.end);
    OFFSET.set(first);
    let page = g.settings.mods.installed[i].native.as_ref()?;
    let playing = current(g);
    if let Some(b) = draw.as_deref_mut() {
        ui::menu_background(b, atlas, 0., 0., w, h, world);
        ui::list_background(b, atlas, 28., h - 34., world);
        ui::centered_text(
            b,
            atlas,
            &Text::literal(lang::get(TRACKS[first].group)),
            0.,
            33.,
            w,
            0xffff_aa00,
        );
        ui::separators(b, atlas, 28., h - 34., world);
        ui::centered_text(
            b,
            atlas,
            &Text::literal(format!(
                "Classic Music   {}/{}",
                number + 1,
                pages(h).count()
            )),
            0.,
            10.,
            w,
            u32::MAX,
        );
    }
    let mut hit = None;
    let mut button = |x: f32, y: f32, width: f32, label: Text, enabled: bool, action: Action| {
        let (mx, my) = g.cursor.pixel();
        let hover = enabled && mx >= x && mx < x + width && my >= y && my < y + 20.;
        if hover {
            hit = Some(action);
        }
        if let Some(b) = draw.as_deref_mut() {
            ui::button(b, atlas, x, y, width, 20., &label, enabled, hover);
        }
    };
    let mut y = 48.;
    for t in &TRACKS[first..end] {
        let Some((j, s)) = page
            .settings
            .iter()
            .enumerate()
            .find(|(_, s)| s.key == t.key)
        else {
            continue;
        };
        let on = matches!(s.value, NativeSettingValue::Toggle(true));
        let active = playing == Some(t.file);
        button(
            cx - 154.,
            y,
            186.,
            Text::literal(format!(
                "{}: {}",
                lang::get(&s.label),
                if on { "On" } else { "Off" }
            )),
            true,
            Action::Toggle(j),
        );
        button(
            cx + 36.,
            y,
            if active { 57. } else { 118. },
            Text::literal(lang::get("classic_music.play")),
            true,
            Action::Play(t),
        );
        if active {
            button(
                cx + 97.,
                y,
                57.,
                Text::literal(lang::get("classic_music.stop")),
                true,
                Action::Stop(t),
            );
        }
        y += 24.;
    }
    button(
        cx - 154.,
        h - 27.,
        72.,
        Text::literal("<"),
        first > 0,
        Action::Prev,
    );
    button(
        cx - 78.,
        h - 27.,
        156.,
        Text::literal("Done"),
        true,
        Action::Done,
    );
    button(
        cx + 82.,
        h - 27.,
        72.,
        Text::literal(">"),
        end < TRACKS.len(),
        Action::Next,
    );
    hit
}

pub fn click(g: &mut Game<'_>, i: usize) -> Result<()> {
    let Some(action) = controls(g, i, None) else {
        return Ok(());
    };
    g.audio.play_button_click();
    match action {
        Action::Toggle(j) => {
            if let Some(page) = g.settings.mods.installed[i].native.as_mut()
                && let NativeSettingValue::Toggle(on) = &mut page.settings[j].value
            {
                *on = !*on;
                g.handle_option_events(vec![Event::NativeSetting(i, j)])?;
            }
        }
        Action::Play(t) => g.play_music_track(t.event, t.file),
        Action::Stop(t) => {
            if current(g) == Some(t.file) {
                let (music, _) = g.situational_music();
                g.music.stop_playing(music.as_ref(), &mut g.audio);
            }
        }
        Action::Prev => step(g, false),
        Action::Next => step(g, true),
        Action::Done => {
            let events = g.ui.options.back(&mut g.settings);
            g.handle_option_events(events)?;
        }
    }
    Ok(())
}
