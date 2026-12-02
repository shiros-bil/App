// International standing: what a nation is (a state, a partly recognised or unrecognised one, rebels, a
// terrorist organisation) and its reputation (0-100) in the eyes of the world. Aggression and exposed coups
// cost reputation, years of peace bring it back. Standing limits diplomacy (states do not trade or ally with
// terrorists; outcasts rarely find allies) and costs terrorists and outcasts their trade (sanctions, econ.rs).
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
    // the reputation a nation drifts back to in peace
    fn rep_base(&self, o: u16) -> f64 {
        match self.kind(o) {
            Kind::State => 60.0,
            Kind::Partial => 50.0,
            Kind::Unrecognised => 35.0,
            Kind::Rebels => 25.0,
            Kind::Terrorist => 3.0,
        }
    }
    pub fn rep(&self, o: u16) -> f64 {
        self.g.rep.get(o as usize).copied().filter(|v| *v >= 0.0).unwrap_or_else(|| self.rep_base(o))
    }
    pub fn rep_add(&mut self, o: u16, d: f64) {
        let n = self.w.nations.len();
        if self.g.rep.len() < n {
            self.g.rep.resize(n, -1.0);
        }
        let v = self.rep(o);
        self.g.rep[o as usize] = (v + d).clamp(0.0, 100.0);
    }
    // a month: reputations heal toward their base (about 2 % of the distance), faster in peace
    pub fn rep_month(&mut self) {
        for o in self.nations() {
            let base = self.rep_base(o);
            let v = self.rep(o);
            let k = if self.g.war.contains(&o) || (o == self.g.player && !self.g.war.is_empty()) { 0.005 } else { 0.02 };
            self.rep_add(o, (base - v) * k);
        }
    }
    // the world's word for it
    pub fn rep_name(&self, o: u16) -> &'static str {
        if self.kind(o) == Kind::Terrorist {
            return "Террористы";
        }
        let r = self.rep(o);
        if r < 20.0 {
            "Государство-изгой"
        } else if r < 40.0 {
            "Неприятная держава"
        } else if r < 60.0 {
            "Нейтральная держава"
        } else if r < 80.0 {
            "Уважаемая держава"
        } else {
            "Образцовая держава"
        }
    }
    // outcasts: terrorists and the worst reputations; normal states keep away from them
    pub fn outcast(&self, o: u16) -> bool {
        self.kind(o) == Kind::Terrorist || self.rep(o) < 20.0
    }
    // can these two deal at all? (states do not trade or ally with terrorists)
    pub fn will_deal(&self, a: u16, b: u16) -> Result<(), String> {
        let (ka, kb) = (self.kind(a), self.kind(b));
        if kb == Kind::Terrorist && ka != Kind::Terrorist {
            return Err(format!("{} — террористическая организация: с ней не ведут дел", self.nm(b)));
        }
        if ka == Kind::Terrorist && kb != Kind::Terrorist {
            return Err(format!("{} не ведёт дел с террористами", self.nm(b)));
        }
        Ok(())
    }
    // how one nation sees another, -100..100, and a word for it
    pub fn view_of(&self, viewer: u16, o: u16) -> (f64, &'static str) {
        if self.kind(o) == Kind::Terrorist && self.kind(viewer) != Kind::Terrorist {
            return (-100.0, "Считает террористами");
        }
        let p = self.g.player;
        let rel = if o == p { self.g.rel.get(&viewer).copied().unwrap_or(0.0) } else { 0.0 };
        let ally = o == p && self.g.allies.contains(&viewer);
        let war = o == p && self.g.war.contains(&viewer);
        let v = (rel + (self.rep(o) - 60.0) * 0.8 + if ally { 60.0 } else { 0.0 }).clamp(-100.0, 100.0);
        let w = if war {
            "Воюет с вами"
        } else if ally {
            "Союзник"
        } else if v > 40.0 {
            "Дружественно"
        } else if v > 10.0 {
            "Благожелательно"
        } else if v > -15.0 {
            "Нейтрально"
        } else if v > -45.0 {
            "Настороженно"
        } else {
            "Враждебно"
        };
        (if war { -100.0 } else { v }, w)
    }
    // the nation's capital (a capital city inside its own original land), if it still holds it
    pub fn capital(&self, o: u16) -> Option<String> {
        for c in &self.w.cities {
            if !c.cap {
                continue;
            }
            let ci = self.cell_at(c.x, c.y);
            let rg = self.w.reg[ci];
            if rg != 0 && self.w.regions[rg as usize - 1].nat == o {
                return Some(c.name.clone());
            }
        }
        None
    }
}
