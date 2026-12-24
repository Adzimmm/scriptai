//! Every control on one picture: `cargo run -p sa-kit --features shot --example gallery`.
use sa_kit::*;

fn draw(ui: &mut egui::Ui) {
    let p = pal(ui);
    egui::Frame::new().fill(p.panel).inner_margin(24.0).show(ui, |ui| {
        ui.set_min_size(ui.available_size());
        title(ui, "THE LAST LAMP");
        text(ui, "Rain hammers the windows. Lampu besar tu mati ke? 0123456789");
        note(ui, "14 pages, 13 min 25 sec");
        section(ui, "Characters");
        ui.horizontal(|ui| {
            button(ui, "Restore");
            primary(ui, "Export PDF");
            quiet(ui, "Cancel");
            Button::new("Accept").kind(Kind::Ai).show(ui);
            Button::new("Delete scene").kind(Kind::Danger).show(ui);
            Button::new("Export").icon(Icon::Export).show(ui);
            Button::new("Character").menu().show(ui);
            Button::new("Send").enabled(false).show(ui);
            Button::icon_only(Icon::SidebarLeft, "Script Map").chosen(true).show(ui);
            link(ui, "Change…");
        });
        ui.horizontal(|ui| {
            segmented(ui, &mut 0, &[(0, "Script"), (1, "Scenes"), (2, "Board")]);
            switch(ui, &mut true, "a");
            switch(ui, &mut false, "b");
            check(ui, &mut true, "Title page");
            check(ui, &mut false, "Notes");
        });
        radio(ui, true, "PDF", "For actors, clients and printing");
        radio(ui, false, "FDX", "For exchanging files with Final Draft");
        ui.horizontal(|ui| {
            Field::new(&mut "AINA".to_string()).name("Name").width(180.0).show(ui);
            Field::new(&mut String::new()).hint("Find").icon(Icon::Search).width(180.0).show(ui);
        });
        strip(
            ui,
            Who::File,
            Icon::History,
            "The app closed by itself at 22:41.",
            "3 paragraphs are newer than the file.",
            |ui| {
                primary(ui, "Recover");
                button(ui, "Ignore");
            },
        );
        strip(ui, Who::Problem, Icon::Offline, "No internet", "You can still write.", |ui| button(ui, "Try again"));
        ui.allocate_ui(egui::vec2(230.0, 100.0), |ui| {
            menu_frame(&p).show(ui, |ui| {
                ui.spacing_mut().item_spacing.y = 0.0;
                menu_item(ui, "Scene Heading", "⌘1", Some(true), true);
                menu_item(ui, "Action", "⌘2", Some(false), true);
                menu_line(ui);
                menu_item(ui, "Shot", "⌘7", Some(false), false);
            });
        });
        ui.horizontal_wrapped(|ui| {
            for i in Icon::ALL {
                icon(ui, *i, 15.0, p.ink);
            }
        });
    });
}

fn main() {
    let dir = std::env::args().nth(1).unwrap_or_else(|| "target/shots".into());
    shot::Shot::new(900.0, 620.0).run(format!("{dir}/kit-light.png"), draw);
    shot::Shot::new(900.0, 620.0).dark(true).run(format!("{dir}/kit-dark.png"), draw);
}
