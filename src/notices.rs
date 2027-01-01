use eframe::egui::*;

pub fn show(ctx: &Context, open: &mut bool, accent: Color32, reduced: bool, demo: bool) -> bool {
    if ctx.input(|i| i.key_pressed(Key::Escape)) {
        *open = false;
    }
    let screen = ctx.screen_rect();
    let w = screen.width().min(352.);
    let progress = ctx.animate_bool_with_time(
        Id::new("notifications slide"),
        *open,
        if reduced { 0. } else { 0.2 },
    );
    let left = screen.right() - w * progress;
    let mut services = false;
    if progress <= 0. && !*open {
        Area::new(Id::new("alerts toggle"))
            .order(Order::Foreground)
            .movable(false)
            .fixed_pos(pos2(left - 32., screen.center().y - 29.))
            .show(ctx, |ui| {
                let (r, hit) = ui.allocate_exact_size(vec2(32., 58.), Sense::click());
                if hit.on_hover_text("Notifications").clicked() {
                    *open = !*open;
                }
                let p = ui.painter();
                p.rect_filled(r, 8., Color32::from_rgb(23, 26, 32));
                let c = r.center();
                let line = Stroke::new(1.6_f32, accent);
                p.add(Shape::line(
                    [
                        (-8., 5.),
                        (-6., 2.),
                        (-6., -3.),
                        (-4., -7.),
                        (0., -9.),
                        (4., -7.),
                        (6., -3.),
                        (6., 2.),
                        (8., 5.),
                        (-8., 5.),
                    ]
                    .map(|(x, y)| c + vec2(x, y))
                    .to_vec(),
                    line,
                ));
                p.circle_filled(c + vec2(0., 8.), 1.8, accent);
            });
    }
    if progress <= 0. {
        return false;
    }
    Area::new(Id::new("notifications")).order(Order::Foreground).movable(false).constrain(false).fixed_pos(pos2(left,screen.top())).show(ctx,|ui|{
        Frame::NONE.inner_margin(22).fill(Color32::from_rgb(12,14,18)).show(ui,|ui|{
            ui.set_width(w-44.);
            ui.set_height(screen.height()-44.);
            crate::tuning::style(ui,accent,reduced);
            ui.horizontal(|ui|{
 ui.heading(RichText::new("Notifications").monospace().size(25.));
 ui.with_layout(Layout::right_to_left(Align::Center),|ui|{
 if ui.add_sized([36.,36.],Button::new(RichText::new("×").size(24.))).on_hover_text("Close notifications (Esc)").clicked(){*open=false;}
 });
 });
            ScrollArea::vertical().auto_shrink([false,true]).show(ui,|ui|{
                ui.add_space(20.);
                crate::tuning::section(ui,"Compatibility",accent);
                if demo{ui.colored_label(crate::DIM, "Live checks are off in demo.");}else{
                    let states=crate::tuning::service_states();
                    let tools=crate::voltage_ui::tools(ctx);
                    if states.contains(&0){ui.colored_label(crate::DIM, "Some service states are unavailable.");}
                    if states[1]==1 || states[2]==1 {ui.label("Vantage or ImController is running. Check for conflicting profiles if Custom settings revert.");}
                    if states[0]==1 {ui.label("Lenovo Hotkeys is running. You may see duplicate overlays.");}
                    if let Some(t)=tools{
                        if t.throttle_stop || t.xtu {ui.label("ThrottleStop or Intel XTU detected. Voltage editing is locked.");}
                        if t.afterburner{ui.label("MSI Afterburner detected. CPU voltage is locked. Avoid applying GPU offsets in two apps.");}
                        if t.toolkit{ui.label("Legion Toolkit detected. Use one power profile manager.");}
                        if !t.voltage_locked()&&!t.afterburner&&!t.toolkit&&!states.contains(&1)&&!states.contains(&0){ui.colored_label(crate::DIM, "No known conflicts detected.");}
                    }else{ui.colored_label(crate::DIM, "Tuning app scan unavailable.");}
                    let message=crate::tuning::current().2;
                    if !message.is_empty(){ui.colored_label(accent,message);}
                }
                if ui.button("Open Services").clicked(){services=true;*open=false;}
                for (title,body) in [("GPU overclocking","Clock limits are not stability guarantees. Save work first. If you see artifacts or crashes, reset both offsets to zero."),("CPU undervolting","Core voltage is shared. Applying replaces the offset on that domain. Unstable offsets can freeze Windows or cause data loss."),("Cooling","Use Custom mode on AC power. Fan levels follow firmware temperature steps. Check actual RPM and temperatures under load.")]{
                    ui.add_space(18.);
                    crate::tuning::section(ui,title,accent);
                    ui.label(body);
                }
            });
        });
    });
    services
}
