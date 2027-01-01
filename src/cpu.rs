use eframe::egui::*;
use std::ptr::null_mut;
use windows_sys::{
    core::GUID,
    Win32::{Foundation::LocalFree, System::Power::*},
};

const GROUP: GUID = GUID::from_u128(0x54533251_82be_4824_96c1_47b60b740d00);
const KEYS: [GUID; 2] = [
    GUID::from_u128(0x36687f9e_e3a5_4dbf_b1dc_15eb381c6863),
    GUID::from_u128(0xbe337238_0d82_4146_a960_4f3749d470c7),
];
const BOOST: [&str; 7] = [
    "Disabled",
    "Enabled",
    "Aggressive",
    "Efficient enabled",
    "Efficient aggressive",
    "Aggressive at guaranteed",
    "Efficient aggressive at guaranteed",
];
type Values = [[Option<u32>; 2]; 2];
#[derive(Clone)]
struct State {
    scheme: GUID,
    baseline: Values,
    draft: Values,
    previous: Option<Values>,
    boost: Vec<u32>,
    message: String,
}
fn same(a: GUID, b: GUID) -> bool {
    a.data1 == b.data1 && a.data2 == b.data2 && a.data3 == b.data3 && a.data4 == b.data4
}
fn scheme() -> Option<GUID> {
    let mut ptr = null_mut();
    unsafe {
        if PowerGetActiveScheme(null_mut(), &mut ptr) != 0 || ptr.is_null() {
            return None;
        }
        let result = *ptr;
        LocalFree(ptr.cast());
        Some(result)
    }
}
fn read(plan: &GUID, i: usize, dc: usize) -> Option<u32> {
    let mut value = 0;
    let result = unsafe {
        if dc == 0 {
            PowerReadACValueIndex(null_mut(), plan, &GROUP, &KEYS[i], &mut value)
        } else {
            PowerReadDCValueIndex(null_mut(), plan, &GROUP, &KEYS[i], &mut value)
        }
    };
    (result == 0).then_some(value)
}
fn available() -> [bool; 2] {
    #[cfg(target_arch = "x86_64")]
    {
        let vendor = std::arch::x86_64::__cpuid(0);
        if (vendor.ebx, vendor.edx, vendor.ecx) != (0x756e6547, 0x49656e69, 0x6c65746e)
            || vendor.eax < 6
        {
            return [false; 2];
        }
        let features = std::arch::x86_64::__cpuid(6).eax;
        [
            features & (1 << 7) != 0 && features & (1 << 10) != 0,
            features & (1 << 1) != 0,
        ]
    }
    #[cfg(not(target_arch = "x86_64"))]
    {
        [false; 2]
    }
}
fn snapshot() -> Option<State> {
    let plan = scheme()?;
    let mut boost = Vec::new();
    for n in 0..7 {
        let (mut value, mut kind, mut size) = (0u32, 0u32, 4u32);
        if unsafe {
            PowerReadPossibleValue(
                null_mut(),
                &GROUP,
                &KEYS[1],
                &mut kind,
                n,
                (&mut value as *mut u32).cast(),
                &mut size,
            )
        } == 0
            && kind == 4
            && size == 4
            && value < 7
            && !boost.contains(&value)
        {
            boost.push(value);
        }
    }
    let caps = available();
    let values = std::array::from_fn(|i| {
        std::array::from_fn(|dc| {
            let access = if dc == 0 {
                ACCESS_AC_POWER_SETTING_INDEX
            } else {
                ACCESS_DC_POWER_SETTING_INDEX
            };
            if !caps[i] || unsafe { PowerSettingAccessCheck(access, &KEYS[i]) } != 0 {
                return None;
            }
            read(&plan, i, dc).filter(|v| if i == 0 { *v <= 100 } else { boost.contains(v) })
        })
    });
    Some(State {
        scheme: plan,
        baseline: values,
        draft: values,
        previous: None,
        boost,
        message: String::new(),
    })
}
fn write(plan: &GUID, i: usize, dc: usize, value: u32) -> bool {
    unsafe {
        (if dc == 0 {
            PowerWriteACValueIndex(null_mut(), plan, &GROUP, &KEYS[i], value)
        } else {
            PowerWriteDCValueIndex(null_mut(), plan, &GROUP, &KEYS[i], value)
        }) == 0
    }
}
fn apply(state: &mut State, target: Values) {
    if !scheme().is_some_and(|p| same(p, state.scheme)) {
        state.message = "The active Windows plan changed. Refresh before applying.".into();
        return;
    }
    for i in 0..2 {
        for dc in 0..2 {
            if target[i][dc].is_some_and(|v| {
                if i == 0 {
                    v > 100
                } else {
                    !state.boost.contains(&v)
                }
            }) || target[i][dc].is_some() != state.baseline[i][dc].is_some()
                || state.baseline[i][dc].is_some_and(|v| read(&state.scheme, i, dc) != Some(v))
            {
                state.message =
                    "Settings changed outside LOQVerse. Refresh before applying.".into();
                return;
            }
        }
    }
    let old = state.baseline;
    let mut writes = Vec::new();
    let mut ok = true;
    for i in 0..2 {
        for dc in 0..2 {
            if target[i][dc] != old[i][dc] {
                if let Some(value) = target[i][dc] {
                    if !write(&state.scheme, i, dc, value) {
                        ok = false;
                        break;
                    }
                    writes.push((i, dc));
                }
            }
        }
        if !ok {
            break;
        }
    }
    if ok {
        ok = unsafe { PowerSetActiveScheme(null_mut(), &state.scheme) } == 0;
    }
    if ok {
        ok = (0..2).all(|i| {
            (0..2).all(|dc| target[i][dc].is_none() || read(&state.scheme, i, dc) == target[i][dc])
        });
    }
    if ok {
        state.previous = Some(old);
        state.baseline = target;
        state.draft = target;
        state.message = "Saved to your Windows power plan.".into();
    } else {
        let mut restored = true;
        for (i, dc) in writes {
            restored &= write(&state.scheme, i, dc, old[i][dc].unwrap());
        }
        restored &= unsafe { PowerSetActiveScheme(null_mut(), &state.scheme) } == 0;
        restored &= (0..2).all(|i| {
            (0..2).all(|dc| old[i][dc].is_none() || read(&state.scheme, i, dc) == old[i][dc])
        });
        state.message=if restored {"Change failed. Previous plan values restored."}else{"Change failed and restoration could not be confirmed. Refresh and check Windows power settings."}.into();
    }
}
const PRESETS: [(&str, &str, u32); 3] = [
    ("Save power", "Favor battery life", 80),
    ("Balanced", "Everyday use", 50),
    ("Faster", "Favor speed", 20),
];

fn choose(draft: &mut Values, dc: usize, value: u32) {
    if draft[0][dc].is_some() {
        draft[0][dc] = Some(value);
    }
}

fn controls(ui: &mut Ui, s: &mut State, accent: Color32) {
    let id = Id::new("processor power source");
    let mut dc = ui
        .data_mut(|d| d.get_temp::<usize>(id))
        .unwrap_or_else(|| usize::from(crate::lenovo::online() == Some(false)));
    if s.draft.iter().flatten().all(Option::is_none) {
        ui.label("Windows doesn’t expose CPU preferences on this power plan.");
        return;
    }
    if s.draft.iter().all(|row| row[dc].is_none()) {
        dc = 1 - dc;
    }
    ui.horizontal(|ui| {
        for (n, label) in ["Plugged in", "On battery"].iter().enumerate() {
            if s.draft.iter().any(|r| r[n].is_some()) {
                ui.selectable_value(&mut dc, n, *label);
            }
        }
    });
    ui.data_mut(|d| d.insert_temp(id, dc));
    ui.add_space(10.);
    if let Some(current) = s.draft[0][dc] {
        ui.columns(3, |cols| {
            for (col, (name, help, v)) in cols.iter_mut().zip(PRESETS) {
                let selected = current == v;
                let (rect, hit) =
                    col.allocate_exact_size(vec2(col.available_width(), 86.), Sense::click());
                let hit = hit.on_hover_cursor(CursorIcon::PointingHand);
                hit.widget_info(|| WidgetInfo::labeled(WidgetType::Button, true, name));
                if hit.clicked() {
                    choose(&mut s.draft, dc, v);
                }
                let k = col.ctx().animate_bool_with_time(
                    hit.id,
                    selected || hit.hovered(),
                    col.style().animation_time,
                );
                let p = col.painter();
                p.rect(
                    rect,
                    10.,
                    Color32::from_gray(21).blend(accent.gamma_multiply(k * 0.11)),
                    Stroke::new(
                        1_f32,
                        if selected {
                            accent
                        } else {
                            Color32::from_gray(55)
                        },
                    ),
                    StrokeKind::Inside,
                );
                p.text(
                    rect.center() - vec2(0., 11.),
                    Align2::CENTER_CENTER,
                    name,
                    FontId::proportional(18.),
                    crate::FG,
                );
                p.text(
                    rect.center() + vec2(0., 14.),
                    Align2::CENTER_CENTER,
                    help,
                    FontId::proportional(14.),
                    crate::DIM,
                );
            }
        });
        if !PRESETS.iter().any(|v| v.2 == current) {
            ui.label("Using a custom Windows preference.");
        }
    }
    ui.add_space(8.);
    ui.collapsing("Fine-tune speed and turbo boost", |ui| {
        if let Some(value) = s.draft[0][dc].as_mut() {
            ui.label("Lower values favor speed. Higher values save energy.");
            ui.spacing_mut().slider_width = (ui.available_width() - 105.).clamp(110., 410.);
            ui.add(Slider::new(value, 0..=100).suffix(" %"));
        }
        if let Some(value) = s.draft[1][dc].as_mut() {
            ui.label("Turbo boost lets the CPU temporarily run faster. It can also increase heat.");
            ComboBox::from_id_salt(("boost", dc))
                .selected_text(BOOST[*value as usize])
                .show_ui(ui, |ui| {
                    for &v in &s.boost {
                        ui.selectable_value(value, v, BOOST[v as usize]);
                    }
                });
        }
    });
    ui.add_space(8.);
    if s.draft != s.baseline {
        for (n, name) in ["Plugged in", "On battery"].iter().enumerate() {
            if s.draft[0][n] != s.baseline[0][n] {
                let v = s.draft[0][n].unwrap();
                let preset = PRESETS.iter().find(|p| p.2 == v).map_or("Custom", |p| p.0);
                ui.label(format!("{name}  →  {preset}  ·  Energy preference {v}%"));
            }
            if s.draft[1][n] != s.baseline[1][n] {
                ui.label(format!(
                    "{name}  →  Turbo boost · {}",
                    BOOST[s.draft[1][n].unwrap() as usize]
                ));
            }
        }
    }
    ui.horizontal_wrapped(|ui| {
        if ui
            .add_enabled(
                s.draft != s.baseline,
                Button::new("Apply changes").fill(accent.gamma_multiply(0.22)),
            )
            .clicked()
        {
            apply(s, s.draft);
        }
        if ui
            .add_enabled(s.draft != s.baseline, Button::new("Discard"))
            .clicked()
        {
            s.draft = s.baseline;
        }
        if let Some(old) = s.previous {
            if ui.button("Undo last change").clicked() {
                apply(s, old);
            }
        }
    });
    if !s.message.is_empty() {
        ui.label(&s.message);
    }
}
fn card(ui: &mut Ui, body: impl FnOnce(&mut Ui)) {
    Frame::NONE
        .fill(Color32::from_rgb(13, 16, 21))
        .inner_margin(20)
        .corner_radius(12.)
        .stroke(Stroke::new(1_f32, Color32::from_gray(45)))
        .show(ui, |ui| {
            ui.set_width(ui.available_width());
            body(ui);
        });
}
pub fn show(ui: &mut Ui, demo: bool, accent: Color32) -> bool {
    let key = Id::new("cpu policy session");
    let mut state = ui.data_mut(|d| d.get_temp::<State>(key));
    let mut opened = ui
        .data_mut(|d| d.get_temp::<bool>(key.with("opened")))
        .unwrap_or(false);
    if !opened && !demo {
        state = snapshot();
        opened = true;
    }
    let mut power = false;
    ScrollArea::vertical().auto_shrink([false,true]).id_salt("cpu tuning").show(ui,|ui|{
        Frame::NONE.inner_margin(26).show(ui,|ui|{
            ui.set_width(ui.available_width().min(980.));
            ui.heading(RichText::new("CPU tuning").monospace().size(30.));
            if let Some(hw)=crate::sensors::win::IDENTITY.get(){ui.colored_label(crate::DIM,&hw.cpu);}
            ui.add_space(16.);
            card(ui,|ui|{
                ui.heading("Speed & battery life");
                ui.label("Choose how Windows balances speed and power. This won’t change CPU voltage.");
                ui.add_space(10.);
                if let Some(s)=state.as_mut(){controls(ui,s,accent);}
                else{ui.label(if demo{"Demo · Windows settings are hidden."}else{"Windows power plan unavailable."});}
                ui.add_space(6.);
                ui.horizontal_wrapped(|ui|{
                    if ui.add_enabled(!demo,Button::new("Refresh").frame(false)).on_hover_text("Reload the Windows plan and clear pending edits").clicked(){state=snapshot();}
                    ui.colored_label(crate::DIM,"Applied changes stay in your current Windows power plan.");
                });
            });
            ui.add_space(14.);
            card(ui,|ui|{
                ui.heading("Undervolting");
                ui.label("Lowering CPU voltage may reduce heat. Too little voltage can freeze or restart Windows.");
                ui.colored_label(crate::DIM,"Unsure? Leave this alone. The speed controls above work independently.");
                ui.add_space(8.);
                ui.collapsing("Advanced voltage controls",|ui|crate::voltage_ui::show(ui,demo,accent));
            });
            ui.add_space(14.);
            power=ui.button("Adjust power limits & fans").clicked();
        });
    });
    ui.data_mut(|d| {
        d.insert_temp(key.with("opened"), opened);
        if let Some(s) = state {
            d.insert_temp(key, s);
        } else {
            d.remove::<State>(key);
        }
    });
    power
}
#[test]
fn speed_preset_only_stages_the_selected_source() {
    let mut draft = [[Some(33), Some(61)], [Some(1), Some(2)]];
    choose(&mut draft, 1, 80);
    assert_eq!(draft, [[Some(33), Some(80)], [Some(1), Some(2)]]);
    draft[0][0] = None;
    choose(&mut draft, 0, 20);
    assert_eq!(draft[0][0], None);
}
#[test]
#[ignore = "reads local Windows CPU policies without changing them"]
fn local_cpu_policies() {
    let state = snapshot().expect("No Windows power plan");
    println!("Available CPU policies AC/DC: {:?}", state.baseline);
    assert!(state.baseline[0].iter().flatten().all(|v| *v <= 100));
    assert!(state.baseline[1]
        .iter()
        .flatten()
        .all(|v| state.boost.contains(v)));
}
