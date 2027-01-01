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
        state.message =
            "Windows plan updated and values confirmed. Firmware may further limit CPU behavior."
                .into();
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
    ScrollArea::vertical().id_salt("cpu tuning").show(ui,|ui|{
        Frame::NONE.inner_margin(28).show(ui,|ui|{
            ui.heading(RichText::new("CPU Undervolting").monospace().size(30.));
            if let Some(hw)=crate::sensors::win::IDENTITY.get() {ui.weak(&hw.cpu);}
            ui.add_space(12.);
            crate::tuning::section(ui,"Voltage controls",accent);
            crate::voltage_ui::show(ui,demo,accent);
            ui.add_space(18.);
            crate::tuning::section(ui,"CPU performance",accent);
            ui.label("Windows processor policies · active power plan");
            ui.weak("These settings control performance preference and boost behavior. They do not change voltage offsets.");
            ui.horizontal(|ui|{
                if ui.add_enabled(!demo,Button::new("Refresh support")).clicked() {state=snapshot();}
                power=ui.button("Open power & fans").clicked();
            });
            if let Some(s)=&mut state {
                for i in 0..2 {
                    if s.draft[i].iter().all(Option::is_none) {continue;}
                    ui.add_space(14.);
                    crate::tuning::section(ui,if i==0 {"Energy / performance preference"}else{"Turbo boost policy"},accent);
                    if i==0 {ui.weak("0 favors performance · 100 favors energy savings");}
                    for dc in 0..2 {
                        let Some(value)=s.draft[i][dc].as_mut() else {continue;};
                        ui.push_id((i,dc),|ui|ui.horizontal(|ui|{
                            ui.add_sized(vec2(100.,25.),Label::new(if dc==0 {"Plugged in"}else{"On battery"}));
                            if i==0 {ui.add(Slider::new(value,0..=100).suffix(" %"));}
                            else {ComboBox::from_id_salt("boost").selected_text(BOOST[*value as usize]).show_ui(ui,|ui|{
                                for &v in &s.boost {ui.selectable_value(value,v,BOOST[v as usize]);}
                            });}
                        }));
                    }
                }
                if s.baseline.iter().flatten().all(Option::is_none) {
                    ui.weak("No verified processor policy controls are available on this CPU and Windows plan.");
                }
                ui.add_space(16.);
                ui.horizontal(|ui|{
                    if ui.add_enabled(s.draft!=s.baseline,Button::new("Apply policies")).clicked() {apply(s,s.draft);}
                    if ui.add_enabled(s.previous.is_some(),Button::new("Restore previous")).clicked() {if let Some(old)=s.previous {apply(s,old);}}
                    if ui.button("Discard edits").clicked(){s.draft=s.baseline;}
                });
                if !s.message.is_empty(){ui.colored_label(accent,&s.message);}
                ui.weak("Changes affect the active Windows plan and persist in Windows. Refresh after changing plans. Restore previous is available during this session.");
            } else {ui.weak(if demo {"Demo · Live controls are hidden."} else {"Windows processor policies unavailable."});}
        });
    });
    ui.data_mut(|d| {
        d.insert_temp(key.with("opened"), opened);
        if let Some(s) = state {
            d.insert_temp(key, s);
        }
    });
    power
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
