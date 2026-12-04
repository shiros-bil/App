// International standing, done the realist way: there is no single world opinion that punishes every war.
// Each nation sees another through its own interests:
// - blocs: the West, the East, the non-aligned (members side with each other, rivals distrust each other);
// - weight: big economies are courted by everyone (trade, investment, markets);
// - aggression is judged by who was hit: the victim and its friends are outraged, the aggressor's neighbours feel
//   threatened, its own bloc looks away, the victim's rivals approve, far-away states barely notice; it fades
//   over about two years (half-life);
// - the enemy of my enemy is my friend;
// - terrorist organisations are shunned by every state.
// Sanctions follow from it: they come from the nations that are hostile, and they bite as hard as those nations'
// share of the world economy (the West alone can not cut a country off when China, India and the Gulf trade).
use crate::sim::Sim;

#[derive(Clone, Copy, PartialEq)]
pub enum Kind {
    State,
    Partial,
    Unrecognised,
    Rebels,
    Terrorist,
}

// designated terrorist organisations (UN Security Council and US lists): ISIS West Africa, al-Shabaab, JNIM
// (al-Qaeda in the Sahel), the Houthis (US FTO since 2025)
const TERROR: &[&str] = &["isw", "shb", "jnm", "hou"];
// states recognised by part of the world
const PARTIAL: &[&str] = &["xk", "tw", "eh", "ps"];
// states hardly anyone recognises (by iso, or by name without one)
const UNRECOGNISED: &[&str] = &["dnr", "lnr", "abh", "sos", "pmr", "art", "Сомалиленд", "Северный Кипр"];
// nuclear-armed states
const NUCLEAR: &[&str] = &["us", "ru", "cn", "gb", "fr", "in", "pk", "kp", "il"];
// blocs: 1 the West (NATO, EU, US treaty allies), 2 the East (Russia, China and their close partners);
// everyone else is non-aligned
const WEST: &[&str] = &[
    "us", "ca", "gb", "fr", "de", "it", "es", "pt", "nl", "be", "lu", "dk", "no", "se", "fi", "is", "ie", "pl", "cz", "sk", "hu", "ro", "bg",
    "gr", "hr", "si", "ee", "lv", "lt", "al", "me", "mk", "at", "ch", "jp", "kr", "au", "nz", "il", "tw", "ua", "md", "ge", "xk",
];
const EAST: &[&str] = &["ru", "cn", "by", "ir", "kp", "sy", "ve", "cu", "ni", "er", "dnr", "lnr", "abh", "sos", "pmr", "hou"];
// an aggression a nation committed: [aggressor, victim, day]
const HALF_LIFE_DAYS: f64 = 720.0;

impl Sim {
    pub fn kind(&self, o: u16) -> Kind {
        let nd = &self.w.nations[o as usize];
        let is = |l: &[&str]| l.iter().any(|&k| (!nd.iso.is_empty() && nd.iso == k) || nd.n == k);
        if is(TERROR) {
            Kind::Terrorist
        } else if nd.par.is_some() {
            Kind::Rebels
        } else if is(UNRECOGNISED) {
            Kind::Unrecognised
        } else if is(PARTIAL) {
            Kind::Partial
        } else {
            Kind::State
        }
    }
    pub fn kind_name(&self, o: u16) -> &'static str {
        match self.kind(o) {
            Kind::State => "Признанное государство",
            Kind::Partial => "Частично признанное государство",
            Kind::Unrecognised => "Непризнанное государство",
            Kind::Rebels => "Вооружённая группировка",
            Kind::Terrorist => "Террористическая организация",
        }
    }
    pub fn nuclear(&self, o: u16) -> bool {
        NUCLEAR.contains(&self.w.nations[o as usize].iso.as_str())
    }
    // 0 non-aligned, 1 the West, 2 the East
    pub fn bloc(&self, o: u16) -> u8 {
        let iso = self.w.nations[o as usize].iso.as_str();
        if WEST.contains(&iso) {
            1
        } else if EAST.contains(&iso) {
            2
        } else {
            0
        }
    }
    pub fn bloc_name(&self, o: u16) -> &'static str {
        match self.bloc(o) {
            1 => "Западный блок",
            2 => "Восточный блок",
            _ => "Неприсоединившиеся",
        }
    }
    // a war started: the world will judge it (see view_of)
    pub fn note_aggression(&mut self, a: u16, v: u16) {
        self.g.aggr.push([a as i64, v as i64, self.g.day]);
        let cut = self.g.day - (HALF_LIFE_DAYS * 4.0) as i64;
        self.g.aggr.retain(|x| x[2] >= cut);
    }
    // nations whose land touches
    pub fn borders(&self, a: u16, b: u16) -> bool {
        self.terr(a).iter().any(|&r| self.w.nb[r as usize].iter().any(|&q| self.g.owner[q as usize] == b))
    }
    pub fn share_of_world(&self, o: u16) -> f64 {
        let world: f64 = self.nations().iter().map(|&x| self.income(x)).sum::<f64>().max(1.0);
        self.income(o) / world
    }
    fn friends(&self, a: u16, b: u16) -> bool {
        let p = self.g.player;
        (a == p && self.g.allies.contains(&b))
            || (b == p && self.g.allies.contains(&a))
            || (self.bloc(a) != 0 && self.bloc(a) == self.bloc(b))
            || self.same_union(a, b, crate::unions::MIL)
            || self.same_union(a, b, crate::unions::ECON)
    }
    fn at_war_pair(&self, a: u16, b: u16) -> bool {
        let p = self.g.player;
        if a == p {
            return self.g.war.contains(&b);
        }
        if b == p {
            return self.g.war.contains(&a);
        }
        let k = if a < b { a as u32 * 65536 + b as u32 } else { b as u32 * 65536 + a as u32 };
        self.g.aw_t.contains_key(&k)
    }
    // how `viewer` sees `o`, -100..100, and the word for it
    pub fn view_of(&self, viewer: u16, o: u16) -> (f64, &'static str) {
        if self.kind(o) == Kind::Terrorist && self.kind(viewer) != Kind::Terrorist {
            return (-100.0, "Считает террористами");
        }
        if self.at_war_pair(viewer, o) {
            return (-100.0, "Воюет");
        }
        let p = self.g.player;
        let mut v = 0.0;
        // what the two have built or broken between them (the player's relations are kept by the game)
        if o == p {
            v += self.g.rel.get(&viewer).copied().unwrap_or(0.0) * 0.6;
        } else if viewer == p {
            v += self.g.rel.get(&o).copied().unwrap_or(0.0) * 0.6;
        }
        // blocs
        let (bv, bo) = (self.bloc(viewer), self.bloc(o));
        if bv != 0 && bv == bo {
            v += 35.0;
        } else if bv != 0 && bo != 0 {
            v -= 25.0;
        }
        // weight: everyone wants the markets of a big economy
        v += (self.share_of_world(o) * 100.0 * 1.5).min(20.0);
        // unrecognised states and armed groups are kept at arm's length by most
        match self.kind(o) {
            Kind::Unrecognised => v -= 15.0,
            Kind::Rebels => v -= 20.0,
            _ => {}
        }
        // aggressions, judged by who was hit
        let mut near: Option<bool> = None;
        for x in &self.g.aggr {
            if x[0] != o as i64 {
                continue;
            }
            let victim = x[1] as u16;
            let age = (self.g.day - x[2]).max(0) as f64;
            // it does not fade while the war goes on
            let fade = if self.at_war_pair(o, victim) { 1.0 } else { 0.5f64.powf(age / HALF_LIFE_DAYS) };
            let hit = if victim == viewer {
                -70.0
            } else if self.kind(victim) == Kind::Terrorist || self.kind(victim) == Kind::Rebels {
                // fighting terrorists or rebels is seen as fair by most
                3.0
            } else if self.friends(viewer, victim) {
                -30.0
            } else if self.bloc(viewer) != 0 && self.bloc(viewer) == bo {
                -2.0
            } else if self.bloc(viewer) != 0 && self.bloc(victim) != 0 && self.bloc(viewer) != self.bloc(victim) {
                // the victim's rivals quietly approve
                6.0
            } else if *near.get_or_insert_with(|| self.borders(viewer, o)) {
                -15.0
            } else {
                -5.0
            };
            v += hit * fade;
        }
        // the enemy of my enemy: wars against nations the viewer is at war with
        if o == p {
            if self.g.war.iter().any(|&e| self.at_war_pair(viewer, e)) {
                v += 40.0;
            }
        }
        // aid buys goodwill, most of all among poorer nations (~+15 for 0.5 % of GDP)
        if o == p {
            let aid = self.bud(p).map(|b| b.spend.get(crate::econ::L_AID).copied().unwrap_or(0.0)).unwrap_or(0.0);
            let poor = if self.gdp_pc(viewer) < 15000.0 { 1.5 } else { 1.0 };
            v += (aid * 30.0 * poor).min(25.0);
        }
        // a new road to the bomb alarms the world (research.rs)
        v += self.nuke_penalty(o);
        let ally = (o == p && self.g.allies.contains(&viewer)) || (viewer == p && self.g.allies.contains(&o));
        if ally {
            v += 40.0;
        }
        let v = v.clamp(-100.0, 100.0);
        let w = if ally {
            "Союзник"
        } else if v > 45.0 {
            "Дружественно"
        } else if v > 15.0 {
            "Благожелательно"
        } else if v > -15.0 {
            "Нейтрально"
        } else if v > -45.0 {
            "Настороженно"
        } else {
            "Враждебно"
        };
        (v, w)
    }
    // the share of the world economy that has turned against a nation (views below -50, or at war with it):
    // that is how hard sanctions bite
    pub fn sanctions(&self, o: u16) -> f64 {
        if self.kind(o) == Kind::Terrorist {
            return 1.0;
        }
        let world: f64 = self.nations().iter().map(|&x| self.income(x)).sum::<f64>().max(1.0);
        let mut big: Vec<u16> = self.nations();
        big.sort_by(|a, b| self.income(*b).partial_cmp(&self.income(*a)).unwrap_or(std::cmp::Ordering::Equal));
        let mut hostile = 0.0;
        // partners in an economic union never sanction each other (the single market stays open)
        for &x in big.iter().filter(|&&x| x != o).take(25) {
            if self.view_of(x, o).0 < -50.0 && !self.same_union(x, o, crate::unions::ECON) {
                hostile += self.income(x);
            }
        }
        (hostile / world).clamp(0.0, 1.0)
    }
    // standing in the world: the GDP-weighted view of the 25 biggest economies, as 0..100
    pub fn rep(&self, o: u16) -> f64 {
        let mut big: Vec<u16> = self.nations();
        big.sort_by(|a, b| self.income(*b).partial_cmp(&self.income(*a)).unwrap_or(std::cmp::Ordering::Equal));
        let (mut s, mut w) = (0.0, 0.0);
        for &x in big.iter().filter(|&&x| x != o).take(25) {
            let g = self.income(x);
            s += self.view_of(x, o).0 * g;
            w += g;
        }
        if w <= 0.0 {
            return 50.0;
        }
        (50.0 + s / w / 2.0).clamp(0.0, 100.0)
    }
    pub fn rep_name(&self, o: u16) -> &'static str {
        if self.kind(o) == Kind::Terrorist {
            return "Террористы";
        }
        let r = self.rep(o);
        if r < 20.0 {
            "Государство-изгой"
        } else if r < 38.0 {
            "Неприятная держава"
        } else if r < 62.0 {
            "Нейтральная держава"
        } else if r < 80.0 {
            "Уважаемая держава"
        } else {
            "Образцовая держава"
        }
    }
    // under heavy sanctions (a third of the world economy or more against it)
    pub fn outcast(&self, o: u16) -> bool {
        self.sanctions(o) >= 0.33
    }
    // can `a` make a deal with `b`? (states do not deal with terrorists; very hostile ones refuse)
    pub fn will_deal(&self, a: u16, b: u16) -> Result<(), String> {
        let (ka, kb) = (self.kind(a), self.kind(b));
        if kb == Kind::Terrorist && ka != Kind::Terrorist {
            return Err(format!("{} — террористическая организация: с ней не ведут дел", self.nm(b)));
        }
        if ka == Kind::Terrorist && kb != Kind::Terrorist {
            return Err(format!("{} не ведёт дел с террористами", self.nm(b)));
        }
        let (v, _) = self.view_of(b, a);
        if v < -60.0 {
            return Err(format!("{} отказывается: отношения слишком враждебные", self.nm(b)));
        }
        Ok(())
    }
    // the nation's capital (a capital city inside its own original land), if it still holds it
    pub fn capital(&self, o: u16) -> Option<String> {
        for c in &self.w.cities {
            if !c.cap {
                continue;
            }
            let ci = self.cell_at(c.x, c.y);
            let rg = self.w.reg[ci];
            if rg != 0 && self.w.regions[rg as usize - 1].nat == o && self.g.owner[rg as usize - 1] == o {
                return Some(c.name.clone());
            }
        }
        None
    }
}
