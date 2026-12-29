
mod shots {
    use super::*;
    use crate::pages::bot_turn::hand::{Help, State};
    use crate::pages::bot_view::change;

    fn save(rt: &mut Runtime<crate::App>, name: &str) {
        for _ in 0..40 { rt.frame(1.0 / 60.0); }
        let (w, h, data) = rt.capture_subtree_pixels("bot-shell").expect(name).to_rgba().unwrap();
        let dir = std::env::var("SHOTS").unwrap();
        image::save_buffer(format!("{dir}/{name}.png"), &data, w as u32, h as u32, image::ExtendedColorType::Rgba8).unwrap();
    }

    fn help(bot: i64, name: &str, task: &str, state: State) -> Help {
        Help { turn: 3, bot, name: name.into(), task: task.into(), kept: Vec::new(), state, answer: "x".into(), outside: false, given: false }
    }

    #[test]
    #[ignore]
    fn take() {
        let (_dir, mut rt) = page(&[
            (true, "halo"),
            (false, "Halo! Mau dibantu apa hari ini?"),
            (true, "Siapkan promosi kopi gula aren: riset trennya, hitung harga jualnya, dan tulis satu caption"),
            (false, "Kopi gula aren lagi naik, jadi ini waktu yang pas buat promosi.\n\n- **Tren:** pencarian naik 40% di Jakarta tahun ini.\n- **Harga jual:** Rp22.000 per gelas, untungnya sekitar 45%.\n\n**Caption:** Manisnya pas, kopinya nendang. Cobain gula aren kami hari ini!"),
        ]);
        crate::i18n::set_indonesian(true);
        let ids: Vec<i64> = [("Riset", "Cari fakta, tren, dan harga di web"), ("Penulis", "Tulis caption, email, dan promosi"), ("Keuangan", "Hitung harga, untung, dan anggaran")]
            .iter().map(|(name, job)| change(&mut rt.state, |f, db| f.add_scoped(db, (*name).into(), (*job).into(), None)).unwrap()).collect();
        let all = vec![
            help(ids[0], "Riset", "Cari tren kopi gula aren di Jakarta", State::Done),
            help(ids[2], "Keuangan", "Hitung harga jual kopi gula aren", State::Done),
            help(ids[1], "Penulis", "Tulis satu caption promosi", State::Failed("Kuota AI habis".into())),
        ];
        rt.state.chat.helped = all.clone();
        rt.invalidate();
        save(&mut rt, "1-chat");
        rt.state.bot_ui.helped = Some(3);
        rt.invalidate();
        save(&mut rt, "2-dibantu");
        press(&mut rt, "bot-panel-toggle");
        save(&mut rt, "3-kartu");
        press(&mut rt, "bot-panel-toggle");
        rt.state.bot_ui.helped = None;
        rt.state.chat.thread.push((true, "bikin versi buat roti juga".into()));
        let (work, steps) = crate::pages::bot_work::Work::start([]);
        for mut one in all { one.state = if one.name == "Riset" { State::Done } else { State::Works(crate::i18n::t("Thinking").into()) };
            steps.send(crate::pages::bot_work::Step::Help(Box::new(one))).unwrap(); }
        rt.state.chat.work = Some(work);
        rt.state.chat.work.as_mut().unwrap().refresh();
        let (_tx, rx) = std::sync::mpsc::channel();
        rt.state.chat.waiting = Some((rx, crate::pages::assistant_make::Want::Chat));
        rt.invalidate();
        save(&mut rt, "4-kerja");
        rt.set_viewport((560.0, 760.0), 1.0);
        save(&mut rt, "5-kecil");
        rt.state.store.write(|db| vestra_core::write_setting(db, "native.theme", "light"));
        rt.set_viewport((1100.0, 760.0), 1.0);
        press(&mut rt, "bot-panel-toggle");
        save(&mut rt, "6-terang");
    }
}
