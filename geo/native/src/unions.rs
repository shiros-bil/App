// Economic and military unions: the real blocs of 2026 (the EU, the EAEU, USMCA, Mercosur, ASEAN, the GCC,
// ECOWAS, the EAC, SACU, the Andean Community, EFTA, CARICOM; NATO, the CSTO, the Alliance of Sahel States,
// ANZUS, the US treaty allies in Asia, the Russia-North Korea treaty). Members can change: the player joins
// and leaves, a member that attacks a fellow member of a military union is thrown out, a nation with no land
// left drops out.
//
// What membership does (econ.rs uses these):
// - economic union: access to the partners' market lifts productivity (a level effect that builds up over
//   ~5 years: 10 % x sqrt(the partners' share of the world economy) — the EU single market is worth ~4 % of
//   GDP to a member, close to the estimates of its gains and of what Brexit cost Britain); a customs union
//   also spares its members most of the damage of their tariffs (their trade is mostly inside); partners never
//   sanction each other; their business cycles move together (a third of the partners' output gap passes
//   on); a common budget (EU) takes ~0.5 % of GDP from the richest members and pays the poorer ones up to
//   3 % in structural funds, which are invested;
// - military union: an attack on a member is an attack on all (the computer members declare war on the
//   aggressor; a member that attacks fights alone), the partners' strength deters attackers, investors fear a war less (half the war penalty on
//   investment and on the debt's rate), and members are held to a defence target (NATO: 2 % of GDP in 2025
//   rising to 3.5 % by 2035 — the Hague summit).
use crate::sim::Sim;
use serde::{Deserialize, Serialize};

pub const ECON: u8 = 0;
pub const MIL: u8 = 1;

pub struct UDef {
    pub id: &'static str,
    pub name: &'static str,
    pub short: &'static str,
    pub kind: u8,
    pub col: [u8; 3],
    // members at the start (ISO codes)
    pub members: &'static str,
    // continents a nation must be on to join (nations.json "c", comma-separated)
    pub cont: &'static str,
    // a customs union (one tariff to the world), a common budget with transfers
    pub customs: bool,
    pub budget: bool,
    // military: the side (1 the West, 2 Russia and its partners, 0 neither); defence target (% of GDP)
    pub side: u8,
    pub defence: f64,
    pub about: &'static str,
}
const fn u(
    id: &'static str, name: &'static str, short: &'static str, kind: u8, col: [u8; 3], members: &'static str, cont: &'static str, customs: bool,
    budget: bool, side: u8, defence: f64, about: &'static str,
) -> UDef {
    UDef { id, name, short, kind, col, members, cont, customs, budget, side, defence, about }
}
pub const DEFS: &[UDef] = &[
    u("eu", "Европейский союз", "ЕС", ECON, [46, 92, 214], "at be bg hr cy cz dk ee fi fr de gr hu ie it lv lt lu mt nl pl pt ro sk si es se", "Europe", true, true, 0, 0.0,
        "Единый рынок 27 стран, таможенный союз и общий бюджет: богатые платят взносы, бедные получают фонды"),
    u("eaeu", "Евразийский экономический союз", "ЕАЭС", ECON, [208, 52, 52], "ru by kz kg am", "Europe,Asia", true, false, 0, 0.0,
        "Таможенный союз и общий рынок труда вокруг России"),
    u("usmca", "Соглашение США–Мексика–Канада", "USMCA", ECON, [64, 140, 220], "us ca mx", "North America", false, false, 0, 0.0,
        "Зона свободной торговли Северной Америки (бывшая НАФТА)"),
    u("mercosur", "Меркосур", "Меркосур", ECON, [40, 170, 90], "ar br py uy bo", "South America", true, false, 0, 0.0,
        "Общий рынок юга Южной Америки (Венесуэла приостановлена)"),
    u("asean", "АСЕАН", "АСЕАН", ECON, [250, 190, 40], "bn kh id la my mm ph sg th vn tl", "Asia", false, false, 0, 0.0,
        "Зона свободной торговли Юго-Восточной Азии (Восточный Тимор принят в 2025)"),
    u("gcc", "Совет сотрудничества арабских государств Персидского залива", "ССАГПЗ", ECON, [30, 150, 140], "sa ae qa kw om bh", "Asia", true, false, 0, 0.0,
        "Таможенный союз нефтяных монархий Залива"),
    u("ecowas", "ЭКОВАС", "ЭКОВАС", ECON, [150, 90, 200], "ng gh sn ci bj tg gm gn lr sl gw cv", "Africa", true, false, 0, 0.0,
        "Экономическое сообщество Западной Африки (Мали, Буркина-Фасо и Нигер вышли в 2025)"),
    u("eac", "Восточноафриканское сообщество", "ВАС", ECON, [230, 120, 40], "ke tz ug rw bi ss cd so", "Africa", true, false, 0, 0.0,
        "Таможенный союз и общий рынок Восточной Африки"),
    u("sacu", "Южноафриканский таможенный союз", "ЮАТС", ECON, [120, 180, 60], "za bw na ls sz", "Africa", true, true, 0, 0.0,
        "Старейший таможенный союз мира: общие пошлины делятся в пользу малых членов"),
    u("can", "Андское сообщество", "АС", ECON, [200, 70, 140], "co ec pe bo", "South America", true, false, 0, 0.0,
        "Таможенный союз андских стран"),
    u("efta", "Европейская ассоциация свободной торговли", "ЕАСТ", ECON, [120, 170, 230], "ch no is li", "Europe", false, false, 0, 0.0,
        "Свободная торговля; через Европейское экономическое пространство — доступ к рынку ЕС"),
    u("caricom", "Карибское сообщество", "КАРИКОМ", ECON, [40, 190, 200], "jm tt bb bs gy sr ht bz lc vc gd dm ag kn", "North America,South America", true, false, 0, 0.0,
        "Общий рынок карибских стран"),
    u("nato", "Организация Североатлантического договора", "НАТО", MIL, [40, 90, 200], "al be bg ca hr cz dk ee fi fr de gr hu is it lv lt lu me nl mk no pl pt ro sk si es se tr gb us",
        "Europe,North America", false, false, 1, 2.0, "Статья 5: нападение на одного — нападение на всех. Цель по обороне: 2% ВВП, к 2035 году — 3,5%"),
    u("csto", "Организация Договора о коллективной безопасности", "ОДКБ", MIL, [200, 50, 50], "ru by kz kg tj", "Europe,Asia", false, false, 2, 0.0,
        "Военный союз вокруг России (Армения заморозила участие)"),
    u("aes", "Альянс государств Сахеля", "АГС", MIL, [200, 150, 50], "ml bf ne", "Africa", false, false, 0, 0.0,
        "Пакт о взаимной обороне военных правительств Сахеля (2023)"),
    u("anzus", "Тихоокеанский договор безопасности", "АНЗЮС", MIL, [60, 160, 200], "au nz us", "Oceania", false, false, 1, 0.0,
        "Союз Австралии, Новой Зеландии и США"),
    u("usasia", "Договоры США о безопасности в Азии", "Союзники США в Азии", MIL, [90, 120, 230], "us jp kr ph", "Asia", false, false, 1, 0.0,
        "Договоры о взаимной обороне США с Японией, Южной Кореей и Филиппинами"),
    u("rukp", "Договор о всеобъемлющем стратегическом партнёрстве России и КНДР", "Россия–КНДР", MIL, [150, 40, 60], "ru kp", "Asia,Europe", false, false, 2, 0.0,
        "Взаимная военная помощь при нападении (2024)"),
];

// a union's members now (Game.unions, by the id of its definition)
#[derive(Serialize, Deserialize, Clone, Default)]
pub struct UState {
    pub id: String,
    pub members: Vec<u16>,
}

pub fn def(id: &str) -> Option<&'static UDef> {
    DEFS.iter().find(|d| d.id == id)
}

impl Sim {
    // the unions of a new game (and of a game saved before they existed)
    pub fn unions_init(&mut self) {
        for d in DEFS {
            if self.g.unions.iter().any(|x| x.id == d.id) {
                continue;
            }
            let mut members = Vec::new();
            for code in d.members.split_whitespace() {
                // the nation that is the country (not an island territory with the same code)
                let best = (0..self.w.nations.len())
                    .filter(|&i| self.w.nations[i].iso == code && self.w.nations[i].par.is_none())
                    .max_by(|&a, &b| self.w.nations[a].gdp.partial_cmp(&self.w.nations[b].gdp).unwrap_or(std::cmp::Ordering::Equal));
                if let Some(i) = best {
                    members.push(i as u16);
                }
            }
            self.g.unions.push(UState { id: d.id.to_string(), members });
        }
    }
    pub fn udef(&self, u: usize) -> &'static UDef {
        def(&self.g.unions[u].id).unwrap_or(&DEFS[0])
    }
    // the unions of a kind a nation belongs to
    pub fn unions_of(&self, o: u16, kind: u8) -> Vec<usize> {
        (0..self.g.unions.len()).filter(|&u| self.udef(u).kind == kind && self.g.unions[u].members.contains(&o)).collect()
    }
    pub fn same_union(&self, a: u16, b: u16, kind: u8) -> bool {
        self.g.unions.iter().enumerate().any(|(u, x)| self.udef(u).kind == kind && x.members.contains(&a) && x.members.contains(&b))
    }
    pub fn union_gdp(&self, u: usize) -> f64 {
        self.g.unions[u].members.iter().filter(|&&m| !self.terr(m).is_empty()).map(|&m| self.income(m)).sum()
    }
    fn world_gdp(&self) -> f64 {
        self.nations().iter().map(|&x| self.income(x)).sum::<f64>().max(1.0)
    }
    // the partners' share of the world economy in the best economic union of `o` (0: none), and whether that
    // union is a customs union
    pub fn union_market(&self, o: u16) -> (f64, bool) {
        let w = self.world_gdp();
        let mut best = (0.0, false);
        for u in self.unions_of(o, ECON) {
            let m = (self.union_gdp(u) - self.income(o)).max(0.0) / w;
            if m > best.0 {
                best = (m, self.udef(u).customs);
            }
        }
        best
    }
    // productivity level the union's market is worth (fraction: 0.04 = +4 %)
    pub fn union_level(&self, o: u16) -> f64 {
        0.10 * self.union_market(o).0.sqrt()
    }
    // the share of the damage of tariffs a customs union spares (its trade is mostly inside)
    pub fn union_tariff_relief(&self, o: u16) -> f64 {
        let (m, cu) = self.union_market(o);
        if cu {
            (m * 3.5).min(0.6)
        } else {
            (m * 1.5).min(0.3)
        }
    }
    // the common budget: what the union pays this member (+) or takes from it (−), % of GDP
    pub fn union_transfer(&self, o: u16) -> f64 {
        let mut t = 0.0;
        for u in self.unions_of(o, ECON) {
            if !self.udef(u).budget {
                continue;
            }
            let ms: Vec<u16> = self.g.unions[u].members.iter().copied().filter(|&m| !self.terr(m).is_empty()).collect();
            let pop: f64 = ms.iter().map(|&m| self.pop_of(m)).sum::<f64>().max(1.0);
            let avg = ms.iter().map(|&m| self.income(m)).sum::<f64>() * 1e6 / pop;
            let pc = self.gdp_pc(o);
            if avg > 0.0 && ms.len() > 1 {
                t += (2.2 * (1.0 - pc / avg)).clamp(-0.5, 3.0);
            }
        }
        t
    }
    // the partners' output gap, weighted by their GDP (business cycles travel inside a union)
    pub fn union_gap(&self, o: u16) -> f64 {
        let (mut s, mut w) = (0.0, 0.0);
        for u in self.unions_of(o, ECON) {
            for &m in &self.g.unions[u].members {
                if m == o || self.terr(m).is_empty() {
                    continue;
                }
                if let Some(b) = self.bud(m) {
                    let g = self.income(m);
                    s += b.gap * g;
                    w += g;
                }
            }
        }
        if w > 0.0 {
            s / w
        } else {
            0.0
        }
    }
    // the defence target of the military unions of `o` (% of GDP; NATO: 2 % in 2025 to 3.5 % in 2035)
    pub fn defence_target(&self, o: u16) -> f64 {
        let year = 2026.0 + self.g.day as f64 / 365.0;
        self.unions_of(o, MIL)
            .iter()
            .map(|&u| {
                let d = self.udef(u).defence;
                if d > 0.0 && self.udef(u).id == "nato" {
                    (2.0 + 0.15 * (year - 2025.0)).min(3.5)
                } else {
                    d
                }
            })
            .fold(0.0, f64::max)
    }
    // what the military partners can put into a war for `o`
    pub fn union_cover(&self, o: u16) -> f64 {
        let mut seen = std::collections::HashSet::new();
        let mut m = 0.0;
        for u in self.unions_of(o, MIL) {
            for &x in &self.g.unions[u].members {
                if x != o && !self.terr(x).is_empty() && seen.insert(x) {
                    m += self.war_pot(x);
                }
            }
        }
        m
    }
    // stronger partners behind it: investors and lenders fear a war half as much
    pub fn union_shield(&self, o: u16) -> bool {
        self.union_cover(o) > self.war_pot(o)
    }

    // ---------------- a war on a member ----------------
    // `a` attacked `v`: a fellow member that attacks is thrown out; the other members of the victim's military
    // unions declare war on the aggressor (the player is called to arms instead)
    pub fn call_allies(&mut self, a: u16, v: u16) {
        let p = self.g.player;
        let mut join: Vec<(u16, &'static str)> = Vec::new();
        for u in self.unions_of(v, MIL) {
            let d = self.udef(u);
            if self.g.unions[u].members.contains(&a) {
                self.g.unions[u].members.retain(|&m| m != a);
                let s = format!("{}: {} исключена из союза за нападение на союзника ({}).", d.short, self.nm(a), self.nm(v));
                self.add_log(s.clone());
                self.toast(s);
                continue;
            }
            for &m in &self.g.unions[u].members {
                if m != v && m != a && !self.terr(m).is_empty() && !self.at_war(m, a) && !join.iter().any(|x| x.0 == m) && !self.is_pup_of(m, a) {
                    join.push((m, d.short));
                }
            }
        }
        for (m, short) in join {
            if m == p {
                let s = format!("{}: союзник {} атакован ({}). Вы можете вступить в войну на его стороне.", short, self.nm(v), self.nm(a));
                self.add_log(s.clone());
                self.toast(s);
                continue;
            }
            if self.at_war(m, a) {
                continue;
            }
            let s = format!("{}: {} вступает в войну против {} на стороне {}.", short, self.nm(m), self.nm(a), self.nm(v));
            self.add_log(s);
            self.declare_war_raw(m, a);
            self.note_join(m, a, v);
            self.pup_follow_war(m, a);
        }
        // the player is asked to help (a button in the war tab for two months)
        if self.unions_of(v, MIL).iter().any(|&u| self.g.unions[u].members.contains(&p)) && a != p && v != p && !self.at_war(p, a) {
            self.g.calls.retain(|c| !(c[0] == v as i64 && c[1] == a as i64));
            self.g.calls.push([v as i64, a as i64, self.g.day]);
        }
    }

    // ---------------- puppets ----------------
    pub fn puppets_of(&self, o: u16) -> Vec<u16> {
        self.g.pup.iter().filter(|(&p, &ov)| ov == o && !self.terr(p).is_empty()).map(|(&p, _)| p).collect()
    }
    // a puppet belongs to its overlord's military unions and to no other: it neither joins nor leaves by itself
    pub fn pup_unions(&mut self) {
        let pups: Vec<(u16, u16)> = self.g.pup.iter().map(|(&p, &o)| (p, o)).collect();
        for u in 0..self.g.unions.len() {
            if self.udef(u).kind != MIL {
                continue;
            }
            for &(p, ov) in &pups {
                let has_o = self.g.unions[u].members.contains(&ov);
                let has_p = self.g.unions[u].members.contains(&p);
                if has_o && !has_p && !self.terr(p).is_empty() {
                    self.g.unions[u].members.push(p);
                } else if !has_o && has_p {
                    self.g.unions[u].members.retain(|&m| m != p);
                }
            }
        }
    }
    // a war between a and v: the puppets of both go to war on their overlord's side
    pub fn pup_follow_war(&mut self, a: u16, v: u16) {
        for (lord, foe) in [(a, v), (v, a)] {
            for pp in self.puppets_of(lord) {
                if pp == foe || self.at_war(pp, foe) {
                    continue;
                }
                let s = format!("{} вступает в войну против {} вслед за сюзереном ({}).", self.nm(pp), self.nm(foe), self.nm(lord));
                self.add_log(s);
                self.declare_war_raw(pp, foe);
                self.note_join(pp, foe, lord);
            }
        }
    }
    // a puppet that fights for its overlord makes no peace of its own
    pub fn pup_bound(&self, m: u16, e: u16) -> bool {
        self.g.pup.contains_key(&m) && self.g.cw.iter().any(|c| c[0] == m && c[1] == e)
    }

    // ---------------- coalition wars ----------------
    // m entered the war against a on the side of v: the player's enemies are grouped under the leader of their
    // side, the computer coalitions remember whom each member helps
    pub fn note_join(&mut self, m: u16, a: u16, v: u16) {
        let p = self.g.player;
        if a == p {
            let l = self.war_leader(v);
            self.g.wl.insert(m, l);
        } else if m != p {
            let l = self.g.cw.iter().find(|c| c[0] == v && c[1] == a).map(|c| c[2]).unwrap_or(v);
            self.g.cw.retain(|c| !(c[0] == m && c[1] == a));
            self.g.cw.push([m, a, l]);
        }
    }
    // the leader of the side the player fights x on (x itself when it fights alone or its leader is out)
    pub fn war_leader(&self, x: u16) -> u16 {
        match self.g.wl.get(&x) {
            Some(&l) if l != x && self.g.war.contains(&l) && !self.terr(l).is_empty() => l,
            _ => x,
        }
    }
    // the player's wars as coalitions: each leader with its members (the leader first)
    pub fn coalitions(&self) -> Vec<(u16, Vec<u16>)> {
        let mut out: Vec<(u16, Vec<u16>)> = Vec::new();
        for &x in &self.g.war {
            let l = self.war_leader(x);
            match out.iter_mut().find(|c| c.0 == l) {
                Some(c) => {
                    if !c.1.contains(&x) {
                        c.1.push(x)
                    }
                }
                None => out.push((l, vec![x])),
            }
        }
        for c in out.iter_mut() {
            c.1.sort_by_key(|&m| if m == c.0 { 0 } else { 1 });
            if !c.1.contains(&c.0) {
                c.1.insert(0, c.0);
            }
        }
        out
    }
    pub fn coalition_of(&self, leader: u16) -> Vec<u16> {
        self.coalitions().into_iter().find(|c| c.0 == leader || c.1.contains(&leader)).map(|c| c.1).unwrap_or_else(|| vec![leader])
    }
    // the player's share of a coalition war, weighted by what each member can put into it
    pub fn coalition_share(&self, members: &[u16]) -> f64 {
        let (mut s, mut w) = (0.0, 0.0);
        for &m in members {
            let k = self.war_pot(m).max(1.0);
            s += self.war_share(m) * k;
            w += k;
        }
        if w > 0.0 { s / w } else { 0.5 }
    }
    // a name for a coalition: the military union most of its members share, else its leader and allies
    pub fn coalition_name(&self, members: &[u16]) -> String {
        if members.len() <= 1 {
            return self.nm(members.first().copied().unwrap_or(0)).to_string();
        }
        let mut best: Option<(usize, &'static str)> = None;
        for (u, x) in self.g.unions.iter().enumerate() {
            if self.udef(u).kind != MIL {
                continue;
            }
            let n = members.iter().filter(|m| x.members.contains(m)).count();
            if n >= 2 && best.map_or(true, |b| n > b.0) {
                best = Some((n, self.udef(u).short));
            }
        }
        match best {
            Some((_, s)) => format!("{} ({} стран)", s, members.len()),
            None => format!("{} и союзники ({} стран)", self.nm(members[0]), members.len()),
        }
    }
    // the player's war with x ends without terms (a member of a coalition the player made peace with)
    pub fn end_player_war(&mut self, x: u16) {
        let p = self.g.player;
        if !self.g.war.contains(&x) {
            return;
        }
        self.g.war.retain(|&w| w != x);
        self.g.war_me.retain(|&w| w != x);
        self.g.war_t.remove(&x);
        self.g.capit.retain(|&w| w != x);
        self.g.wl.remove(&x);
        self.g.truce.push([p as i64, x as i64, self.g.day + 720]);
        self.g.rel.insert(x, -20.0);
        self.war_cleanup(p, x);
    }
    // a peace between a and b: the nations that fought only to help one of them go home too
    pub fn coalition_peace(&mut self, a: u16, b: u16) {
        let p = self.g.player;
        // a side swallowed whole or made the winner's puppet: its allies fight on, led now by the strongest of them
        for (x, e) in [(a, b), (b, a)] {
            if !self.terr(x).is_empty() && !self.is_pup_of(x, e) {
                continue;
            }
            let helpers: Vec<u16> = self.g.cw.iter().filter(|c| c[2] == x && c[1] == e).map(|c| c[0]).collect();
            if let Some(&nl) = helpers.iter().max_by(|&&m, &&n| self.war_pot(m).partial_cmp(&self.war_pot(n)).unwrap_or(std::cmp::Ordering::Equal)) {
                self.g.cw.retain(|c| !(c[0] == nl && c[1] == e));
                for c in self.g.cw.iter_mut() {
                    if c[2] == x && c[1] == e {
                        c[2] = nl;
                    }
                }
                let s = format!("Война продолжается: союзники {} во главе с {} воюют против {}.", self.nm(x), self.nm(nl), self.nm(e));
                self.add_log(s);
            }
        }
        let ends: Vec<[u16; 3]> = self.g.cw.iter().copied().filter(|c| (c[2] == a && c[1] == b) || (c[2] == b && c[1] == a) || (c[0] == a && c[1] == b) || (c[0] == b && c[1] == a)).collect();
        self.g.cw.retain(|c| !ends.contains(c));
        for c in ends {
            let (m, e) = (c[0], c[1]);
            if m != a && m != b {
                self.end_ai_wars_where(|w| (w[0] == m && w[1] == e) || (w[0] == e && w[1] == m));
                let s = format!("{} выходит из войны с {} вслед за союзником.", self.nm(m), self.nm(e));
                self.add_log(s);
            }
        }
        // the player and a coalition: peace with its leader is peace with all of it
        if a == p || b == p {
            let x = if a == p { b } else { a };
            let members: Vec<u16> = self.g.war.iter().copied().filter(|&m| m != x && self.g.wl.get(&m) == Some(&x)).collect();
            for m in members {
                self.end_player_war(m);
            }
            self.g.wl.remove(&x);
        }
    }
    // computer allies with a common war may march over each other's land (military access): every member of
    // the same military union that is at war with someone its partner also fights
    pub fn access_update(&mut self) {
        let n = self.w.nations.len();
        let mut acc: Vec<Vec<u16>> = vec![Vec::new(); n];
        let p = self.g.player;
        let enemies = |s: &Self, o: u16| -> Vec<u16> {
            if o == p {
                s.g.war.clone()
            } else {
                s.g.ai_war.iter().filter_map(|w| if w[0] == o { Some(w[1]) } else if w[1] == o { Some(w[0]) } else { None }).collect()
            }
        };
        for (u, x) in self.g.unions.iter().enumerate() {
            if self.udef(u).kind != MIL {
                continue;
            }
            let at: Vec<(u16, Vec<u16>)> = x.members.iter().map(|&m| (m, enemies(self, m))).filter(|e| !e.1.is_empty()).collect();
            for (a, ea) in &at {
                for (b, eb) in &at {
                    if a != b && ea.iter().any(|e| eb.contains(e)) && !acc[*a as usize].contains(b) {
                        acc[*a as usize].push(*b);
                    }
                }
            }
        }
        // access that ended (the common war is over): the troops on the partner's land go home
        let old = std::mem::replace(&mut self.access, acc);
        for (o, v) in old.iter().enumerate() {
            for &x in v {
                if !self.access.get(o).map_or(false, |n| n.contains(&x)) && !self.terr(o as u16).is_empty() {
                    self.divs_home(o as u16, x);
                }
            }
        }
    }

    // ---------------- every month ----------------
    pub fn unions_month(&mut self) {
        if self.g.unions.is_empty() {
            self.unions_init();
        }
        let gone: Vec<u16> = self.g.unions.iter().flat_map(|x| x.members.iter().copied()).filter(|&m| self.terr(m).is_empty()).collect();
        for x in self.g.unions.iter_mut() {
            x.members.retain(|m| !gone.contains(m));
        }
        // the player is held to the defence target: allies cool when the player spends far less
        let p = self.g.player;
        let t = self.defence_target(p);
        if t > 0.0 {
            let def = self.bud(p).map(|b| b.spend[0] + b.spend[1]).unwrap_or(0.0);
            if def < t - 0.3 {
                let partners: Vec<u16> = self.unions_of(p, MIL).iter().flat_map(|&u| self.g.unions[u].members.clone()).filter(|&m| m != p).collect();
                for m in partners {
                    let r = self.g.rel.entry(m).or_insert(0.0);
                    *r = (*r - 0.15 * (t - def)).max(-100.0);
                }
            }
        }
    }

    // ---------------- the player joins or leaves ----------------
    // what stands between the player and membership: [condition, met]
    pub fn join_conditions(&self, u: usize) -> Vec<(String, bool)> {
        let p = self.g.player;
        let d = self.udef(u);
        let ms: Vec<u16> = self.g.unions[u].members.iter().copied().filter(|&m| !self.terr(m).is_empty()).collect();
        let mut out = Vec::new();
        if d.kind == MIL {
            out.push(("Не марионетка (её союзы решает сюзерен)".into(), !self.g.pup.contains_key(&p)));
        }
        let cont = &self.w.nations[p as usize].c;
        out.push((format!("Страна в регионе союза ({})", cont_names(d.cont)), d.cont.split(',').any(|c| c == cont)));
        let state = matches!(self.kind(p), crate::standing::Kind::State | crate::standing::Kind::Partial);
        out.push(("Признанное государство".into(), state));
        out.push(("Не воюет ни с одним членом".into(), !ms.iter().any(|&m| self.at_war(p, m))));
        // the members' view, weighted by their GDP
        let (mut s, mut w) = (0.0, 0.0);
        for &m in &ms {
            let g = self.income(m);
            s += self.view_of(m, p).0 * g;
            w += g;
        }
        let view = if w > 0.0 { s / w } else { 0.0 };
        let need = if d.kind == MIL { 15.0 } else { 0.0 };
        out.push((format!("Члены союза относятся к вам хорошо (сейчас {:+.0}, нужно {:+.0})", view, need), view >= need));
        // a nation keeps to one side and one customs union
        if d.kind == MIL {
            let other = self.unions_of(p, MIL).into_iter().any(|x| self.udef(x).side != d.side);
            out.push(("Не состоит в военном союзе другого лагеря".into(), !other));
        } else if d.customs {
            let other = self.unions_of(p, ECON).into_iter().any(|x| self.udef(x).customs);
            out.push(("Не состоит в другом таможенном союзе".into(), !other));
        }
        let stab = self.g.nat[p as usize].stab;
        let b = self.bud(p);
        match d.id {
            "eu" => {
                let infl = b.map(|b| b.infl).unwrap_or(0.0);
                out.push((format!("Стабильность от 50% (сейчас {:.0}%)", stab), stab >= 50.0));
                out.push((format!("Инфляция не выше 10% (сейчас {:.1}%)", infl).replace('.', ","), infl <= 10.0));
                out.push(("Нет санкций против вас".into(), b.map_or(true, |b| b.sanc < 0.05)));
            }
            "nato" => {
                let def = b.map(|b| b.spend[0] + b.spend[1]).unwrap_or(0.0);
                out.push(("Нет идущих войн".into(), self.g.war.is_empty()));
                out.push((format!("Оборона от 1,5% ВВП (сейчас {:.1}%)", def).replace('.', ","), def >= 1.5));
            }
            _ => {}
        }
        out
    }
    pub fn union_cmd(&mut self, u: usize, join: bool) {
        if u >= self.g.unions.len() {
            return;
        }
        let p = self.g.player;
        let d = self.udef(u);
        let member = self.g.unions[u].members.contains(&p);
        if d.kind == MIL && self.g.pup.contains_key(&p) {
            self.toast("Марионетка не решает сама: её военные союзы — союзы сюзерена");
            return;
        }
        let partners: Vec<u16> = self.g.unions[u].members.iter().copied().filter(|&m| m != p).collect();
        if join && !member {
            if let Some((c, _)) = self.join_conditions(u).into_iter().find(|x| !x.1) {
                self.toast(format!("Нельзя вступить ({}): {}", d.short, c.to_lowercase()));
                return;
            }
            self.g.unions[u].members.push(p);
            for m in partners {
                let r = self.g.rel.entry(m).or_insert(0.0);
                *r = (*r + 10.0).min(100.0);
            }
            let s = format!("Вы вступили в союз: {} ({}).", d.name, d.short);
            self.add_log(s.clone());
            self.toast(s);
        } else if !join && member {
            self.g.unions[u].members.retain(|&m| m != p);
            for m in partners {
                let r = self.g.rel.entry(m).or_insert(0.0);
                *r = (*r - 15.0).max(-100.0);
            }
            self.g.nat[p as usize].stab = (self.g.nat[p as usize].stab - 2.0).max(0.0);
            // the player's puppets leave with it
            let pups = self.puppets_of(p);
            self.g.unions[u].members.retain(|m| !pups.contains(m));
            let s = format!("Вы вышли из союза: {} ({}). Его члены недовольны.", d.name, d.short);
            self.add_log(s.clone());
            self.toast(s);
        }
        self.dirty_ui = true;
    }
}

pub fn cont_names(c: &str) -> String {
    c.split(',')
        .map(|x| match x {
            "Europe" => "Европа",
            "Asia" => "Азия",
            "Africa" => "Африка",
            "North America" => "Северная Америка",
            "South America" => "Южная Америка",
            "Oceania" => "Океания",
            _ => x,
        })
        .filter(|s| !s.is_empty())
        .collect::<Vec<_>>()
        .join(", ")
}
