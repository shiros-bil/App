// Research: six branches of technology from 1965 to 2026 and a few beyond (industry, microelectronics,
// artificial intelligence, energy, nuclear weapons, small arms). Every nation starts where it really stands in
// 2026: the United States, China, Taiwan or Korea at the frontier of chips and AI, Afghanistan with the
// industry and rifles of decades ago. What a nation has done before the game is already in its GDP and army;
// what it researches during the game raises productivity, cheapens energy imports and makes its army stronger.
//
// How research goes (orders of magnitude from OECD MSTI and UNESCO UIS, 2023):
// - points are money a month: the country's real R&D (public and business, % of GDP: Israel 6, Korea 4.9,
//   US 3.5, China 2.6, Russia 0.9, India 0.65, the poorest ~0.1), plus whatever the state adds to its science
//   line beyond the start, scaled by human capital as against the start;
// - the nation splits them among the branches by its priorities;
// - a technology costs what the frontier paid for it (billions of $), less what imitation saves: the more of
//   the world economy already has it, the cheaper (licences, imported machines, reverse engineering, people
//   trained abroad), up to ~60 % cheaper (Gerschenkron's advantage of backwardness; Comin & Hobijn 2010: lags
//   of adoption shrink over time);
// - some steps need others: chips need machine tools, the bomb needs reactors, missiles need industry.
// Effects of a step done during the game (the start is already calibrated):
// - productivity (TFP): industry ~1.5 %, chips ~0.8 %, AI ~0.8 % (large models onward ~1.5 %: Acemoglu 2024
//   finds ~0.7 % over ten years, Goldman Sachs 2023 ~7 % of GDP: the middle of the range), energy ~0.5 % and
//   every energy step ~8 % less paid for imported fuel;
// - army quality (the multiplier of every soldier and division): small arms ~4 points a step, chips, AI and
//   industry ~1-1.5 (precision weapons, drones, sensors);
// - nuclear weapons: a state with the bomb is not attacked by a computer nation that has none; every step a
//   new nation takes on that road costs it standing in the world (sanctions follow below -50).
use crate::sim::Sim;
use serde::{Deserialize, Serialize};

pub const NB: usize = 6;
pub const B_IND: usize = 0;
pub const B_MICRO: usize = 1;
pub const B_AI: usize = 2;
pub const B_EN: usize = 3;
pub const B_NUKE: usize = 4;
pub const B_ARMS: usize = 5;

pub struct Tech {
    pub name: &'static str,
    pub year: i32,
    // what the frontier paid for it, billions of $
    pub cost: f64,
    // needs another branch at a level first
    pub req: Option<(usize, u8)>,
    pub desc: &'static str,
}
const fn t(name: &'static str, year: i32, cost: f64, req: Option<(usize, u8)>, desc: &'static str) -> Tech {
    Tech { name, year, cost, req, desc }
}

pub struct Branch {
    pub name: &'static str,
    pub icon: &'static str,
    pub eff: &'static str,
    pub techs: &'static [Tech],
}

pub const BRANCHES: [Branch; NB] = [
    Branch {
        name: "Промышленность",
        icon: "factory",
        eff: "производительность +1,5% за ступень, армия +1,2",
        techs: &[
            t("Тяжёлая индустрия и конвейер", 1965, 0.3, None, "Металлургия, станкостроение, поточные линии"),
            t("Станки с ЧПУ", 1972, 1.0, None, "Числовое программное управление: точность и меньше ручного труда"),
            t("Промышленные роботы", 1980, 3.0, None, "Сварка и покраска роботами на автозаводах"),
            t("Гибкое автоматизированное производство", 1988, 8.0, None, "CAD/CAM: от чертежа к станку без бумаги"),
            t("Бережливое производство и глобальные цепочки", 1995, 15.0, None, "Точно в срок, контейнерная логистика, аутсорсинг"),
            t("Высокоточное машиностроение и композиты", 2003, 30.0, Some((B_MICRO, 3)), "Авиадвигатели, углепластик, турбины"),
            t("Аддитивные технологии", 2010, 60.0, Some((B_MICRO, 4)), "3D-печать металлом: детали, которые нельзя выточить"),
            t("Индустрия 4.0", 2016, 120.0, Some((B_AI, 4)), "Промышленный интернет вещей, цифровые двойники заводов"),
            t("Автономные «тёмные» заводы", 2023, 250.0, Some((B_AI, 6)), "Цеха без людей: роботы и ИИ ведут производство круглосуточно"),
            t("Наноматериалы и биопроизводство", 2029, 500.0, Some((B_AI, 8)), "Перспектива: материалы с заданными свойствами, клеточные фабрики"),
            t("Молекулярное производство", 2033, 900.0, Some((B_MICRO, 11)), "Перспектива: сборка изделий с атомарной точностью"),
        ],
    },
    Branch {
        name: "Микроэлектроника",
        icon: "cpu",
        eff: "производительность +0,8%, армия +1,2 (точное оружие, связь)",
        techs: &[
            t("Интегральные схемы", 1965, 0.5, None, "Первые микросхемы: десятки транзисторов на кристалле"),
            t("Микропроцессоры (10 мкм)", 1971, 2.0, Some((B_IND, 2)), "Процессор на одном кристалле"),
            t("СБИС (1,5 мкм)", 1982, 6.0, Some((B_IND, 3)), "Сверхбольшие интегральные схемы, персональные компьютеры"),
            t("Техпроцесс 0,5 мкм, массовая DRAM", 1993, 15.0, Some((B_IND, 4)), "Память и процессоры для массового рынка"),
            t("Техпроцесс 130 нм", 2001, 35.0, Some((B_IND, 5)), "Медные межсоединения, 300-мм пластины"),
            t("Техпроцесс 28–40 нм", 2009, 70.0, Some((B_IND, 5)), "Основа автомобильной и промышленной электроники"),
            t("Техпроцесс 14–16 нм (FinFET)", 2015, 140.0, Some((B_IND, 6)), "Трёхмерные транзисторы"),
            t("Техпроцесс 7 нм (EUV)", 2019, 250.0, Some((B_IND, 7)), "Литография в экстремальном ультрафиолете"),
            t("Техпроцесс 3–5 нм", 2022, 400.0, Some((B_IND, 7)), "Процессоры смартфонов и ускорители ИИ"),
            t("Техпроцесс 2 нм (GAA)", 2025, 600.0, Some((B_IND, 8)), "Транзисторы с затвором со всех сторон"),
            t("Техпроцесс 1,4 нм (High-NA EUV)", 2028, 900.0, Some((B_IND, 9)), "Перспектива: следующий шаг литографии"),
            t("Промышленные квантовые процессоры", 2032, 1400.0, Some((B_AI, 9)), "Перспектива: квантовые вычисления с коррекцией ошибок"),
        ],
    },
    Branch {
        name: "Искусственный интеллект",
        icon: "bot",
        eff: "производительность +0,8% (с LLM +1,5%), армия +1,5 (с LLM +3)",
        techs: &[
            t("ЭВМ и первые программы ИИ", 1965, 0.2, None, "Вычислительные центры, первые программы-решатели"),
            t("Экспертные системы", 1980, 0.8, Some((B_MICRO, 2)), "Правила, записанные знатоками: диагностика, геология"),
            t("Нейросети и машинное обучение", 1990, 2.0, Some((B_MICRO, 3)), "Обучение на примерах: распознавание почерка, речи"),
            t("Интернет и большие данные", 2000, 6.0, Some((B_MICRO, 3)), "Поисковики, базы данных, первые рекомендательные системы"),
            t("Глубокое обучение на GPU", 2012, 20.0, Some((B_MICRO, 4)), "Компьютерное зрение лучше человека"),
            t("Трансформеры", 2017, 50.0, Some((B_MICRO, 4)), "Архитектура, на которой построены современные модели"),
            t("Большие языковые модели", 2020, 120.0, Some((B_MICRO, 5)), "Модели, пишущие тексты и код"),
            t("Мультимодальные модели и ИИ-ассистенты", 2023, 250.0, Some((B_MICRO, 5)), "Текст, картинки, звук; ассистенты у сотен миллионов людей"),
            t("Рассуждающие модели и ИИ-агенты", 2025, 400.0, Some((B_MICRO, 6)), "Модели, решающие многошаговые задачи сами"),
            t("Автономные ИИ-исследователи", 2028, 700.0, Some((B_MICRO, 9)), "Перспектива: ИИ ведёт научную работу"),
            t("Общий искусственный интеллект", 2032, 1200.0, Some((B_MICRO, 10)), "Перспектива: ИИ на уровне человека во всём"),
        ],
    },
    Branch {
        name: "Энергетика",
        icon: "zap",
        eff: "производительность +0,5%, импорт топлива −8% за ступень",
        techs: &[
            t("Угольные, мазутные ТЭС и ГЭС", 1965, 0.5, None, "Единая энергосистема, крупные плотины"),
            t("АЭС первого поколения", 1970, 3.0, Some((B_IND, 1)), "Первые промышленные реакторы"),
            t("АЭС второго поколения (ВВЭР, PWR)", 1980, 6.0, Some((B_IND, 2)), "Основа мировой атомной энергетики"),
            t("Парогазовые установки", 1990, 10.0, Some((B_IND, 3)), "КПД электростанций на газе до 60%"),
            t("АЭС третьего поколения", 1998, 20.0, Some((B_IND, 4)), "Пассивная безопасность"),
            t("Сланцевая добыча и СПГ", 2008, 35.0, Some((B_IND, 5)), "Горизонтальное бурение, гидроразрыв, сжиженный газ"),
            t("Дешёвая солнечная и ветровая энергия", 2013, 60.0, Some((B_MICRO, 4)), "Солнце и ветер дешевле угля"),
            t("Сетевые накопители и умные сети", 2019, 100.0, Some((B_MICRO, 5)), "Литий-ионные аккумуляторы для энергосистем"),
            t("Малые модульные реакторы", 2024, 180.0, Some((B_IND, 7)), "Реакторы заводской сборки, плавучие АЭС"),
            t("Реакторы IV поколения, замкнутый цикл", 2030, 350.0, Some((B_IND, 8)), "Перспектива: быстрые реакторы, топливо из отходов"),
            t("Термоядерная энергетика", 2035, 700.0, Some((B_IND, 9)), "Перспектива: энергия синтеза"),
        ],
    },
    Branch {
        name: "Ядерное оружие",
        icon: "radiation",
        eff: "сдерживание: страна без бомбы не нападёт; новые шаги — репутация −12",
        techs: &[
            t("Обогащение урана и наработка плутония", 1965, 6.0, Some((B_EN, 2)), "Центрифуги, реакторы-наработчики"),
            t("Атомная бомба", 1966, 10.0, Some((B_IND, 2)), "Ядерное испытание; бомбы на самолётах"),
            t("Термоядерное оружие", 1968, 15.0, Some((B_IND, 3)), "Мегатонные заряды"),
            t("Баллистические ракеты средней дальности", 1972, 20.0, Some((B_IND, 3)), "Удар на 1000–3000 км"),
            t("Межконтинентальные баллистические ракеты", 1975, 35.0, Some((B_IND, 4)), "Удар по любой точке мира"),
            t("Подлодки с баллистическими ракетами (триада)", 1980, 50.0, Some((B_IND, 5)), "Неуязвимый ответный удар"),
            t("Разделяющиеся головные части (РГЧ ИН)", 1985, 70.0, Some((B_MICRO, 3)), "Несколько боеголовок на одной ракете"),
            t("Ядерные крылатые ракеты и малые заряды", 1995, 90.0, Some((B_MICRO, 4)), "Высокоточная доставка, тактическое оружие"),
            t("Гиперзвуковые блоки", 2019, 140.0, Some((B_MICRO, 6)), "Маневрирующие блоки, которые не сбить"),
            t("Космическая противоракетная оборона", 2031, 300.0, Some((B_AI, 8)), "Перспектива: перехват ракет с орбиты"),
        ],
    },
    Branch {
        name: "Стрелковое оружие и экипировка",
        icon: "rifle_hand",
        eff: "армия +4 за ступень",
        techs: &[
            t("Автоматы под промежуточный патрон", 1965, 0.1, None, "АКМ, M16: автомат у каждого солдата"),
            t("Малокалиберные автоматы 5,45 / 5,56 мм", 1974, 0.3, Some((B_IND, 1)), "АК-74, M16A2: меньше отдача, больше патронов"),
            t("ПТРК и ПЗРК второго поколения", 1981, 1.0, Some((B_IND, 2)), "Пехота против танков и вертолётов"),
            t("Бронежилеты и коллиматорные прицелы", 1990, 2.0, Some((B_IND, 3)), "Кевлар, керамика, быстрое прицеливание"),
            t("ПНВ III поколения, ПТРК «выстрелил-забыл»", 1996, 4.0, Some((B_MICRO, 3)), "Бой ночью, Javelin"),
            t("Модульное оружие и тактическая связь", 2005, 8.0, Some((B_MICRO, 4)), "HK416, SCAR; радиостанция у каждого"),
            t("Тепловизоры и цифровая экипировка", 2012, 15.0, Some((B_MICRO, 5)), "«Ратник», FELIN: тепловизор и навигация у бойца"),
            t("Баллистические вычислители и умные прицелы", 2020, 30.0, Some((B_AI, 5)), "Прицел сам ведёт цель; патрон 6,8 мм"),
            t("FPV-дроны и РЭБ в каждом отделении", 2023, 50.0, Some((B_MICRO, 5)), "Дешёвые ударные дроны — главное оружие пехоты"),
            t("Боевые экзоскелеты", 2028, 90.0, Some((B_IND, 9)), "Перспектива: солдат несёт вдвое больше"),
            t("Рои автономных дронов с ИИ", 2032, 150.0, Some((B_AI, 9)), "Перспектива: сотни дронов под управлением ИИ"),
        ],
    },
];

// a nation's research: steps done (now and at the start), points toward the next step ($ millions), priorities
// (0 paused .. 3 high), the army multiplier research has given so far (to apply only its change)
#[derive(Serialize, Deserialize, Clone, Default)]
pub struct Res {
    pub lvl: [u8; NB],
    pub lvl0: [u8; NB],
    pub pts: [f64; NB],
    pub pri: [u8; NB],
    pub mt: f64,
    // R&D of the start (% of GDP, public and business) and the state's science spending then (% of GDP)
    #[serde(default)]
    pub rd0: f64,
    #[serde(default)]
    pub sci0: f64,
}

// gross domestic expenditure on R&D, % of GDP (UNESCO UIS / OECD MSTI, latest years 2021-2023); others follow
// their income
const GERD: &[(&str, f64)] = &[
    ("il", 6.0), ("kr", 4.9), ("tw", 3.8), ("us", 3.5), ("se", 3.4), ("jp", 3.4), ("be", 3.4), ("ch", 3.3), ("at", 3.2), ("de", 3.1),
    ("fi", 3.0), ("dk", 2.9), ("gb", 2.9), ("cn", 2.6), ("is", 2.4), ("nl", 2.3), ("fr", 2.2), ("sg", 2.2), ("si", 2.1), ("no", 1.9),
    ("cz", 1.8), ("ee", 1.8), ("ca", 1.7), ("au", 1.7), ("pt", 1.7), ("es", 1.4), ("hu", 1.4), ("pl", 1.5), ("gr", 1.5), ("nz", 1.5),
    ("ae", 1.5), ("it", 1.3), ("tr", 1.3), ("br", 1.2), ("th", 1.2), ("ie", 1.0), ("my", 1.0), ("eg", 1.0), ("ru", 0.9), ("ir", 0.8),
    ("ma", 0.8), ("in", 0.65), ("qa", 0.7), ("tn", 0.7), ("za", 0.6), ("sa", 0.5), ("ar", 0.5), ("ro", 0.5), ("by", 0.5), ("dz", 0.5),
    ("cu", 0.5), ("kp", 0.5), ("ua", 0.4), ("vn", 0.4), ("cl", 0.4), ("mx", 0.3), ("id", 0.3), ("ph", 0.3), ("co", 0.3), ("pk", 0.2),
    ("kz", 0.1), ("ng", 0.1), ("kw", 0.1),
];

// where the nations stand in 2026: [industry, chips, AI, energy, nuclear, small arms] (steps done). Sources:
// TSMC/Samsung/Intel/SMIC node roadmaps (2025), Stanford AI Index 2025, IAEA PRIS and SIPRI Yearbook 2025
// (warheads and delivery systems), the armies' own equipment programmes. Others follow their income.
const START: &[(&str, [u8; NB])] = &[
    ("us", [9, 10, 9, 8, 9, 9]),
    ("cn", [9, 8, 9, 9, 9, 8]),
    ("ru", [7, 5, 7, 9, 9, 9]),
    ("jp", [9, 7, 7, 8, 0, 7]),
    ("kr", [9, 10, 8, 8, 0, 8]),
    ("tw", [8, 10, 7, 7, 0, 7]),
    ("de", [9, 6, 7, 7, 0, 7]),
    ("fr", [8, 6, 8, 8, 7, 8]),
    ("gb", [8, 5, 8, 7, 7, 8]),
    ("it", [8, 5, 6, 6, 0, 7]),
    ("es", [7, 3, 6, 7, 0, 6]),
    ("nl", [9, 7, 7, 6, 0, 7]),
    ("ch", [9, 5, 7, 6, 0, 6]),
    ("se", [9, 4, 7, 7, 0, 7]),
    ("fi", [8, 4, 7, 7, 0, 7]),
    ("no", [7, 3, 7, 6, 0, 7]),
    ("dk", [8, 3, 7, 7, 0, 6]),
    ("be", [8, 5, 6, 6, 0, 6]),
    ("at", [8, 5, 6, 6, 0, 6]),
    ("ie", [7, 7, 7, 5, 0, 4]),
    ("pl", [7, 3, 6, 6, 0, 7]),
    ("cz", [7, 3, 5, 6, 0, 6]),
    ("hu", [7, 3, 5, 5, 0, 6]),
    ("ua", [6, 3, 5, 5, 0, 9]),
    ("by", [6, 4, 5, 5, 0, 6]),
    ("il", [8, 7, 8, 5, 6, 9]),
    ("tr", [7, 3, 6, 6, 0, 8]),
    ("ir", [5, 2, 5, 4, 1, 6]),
    ("in", [7, 4, 7, 7, 7, 6]),
    ("pk", [4, 2, 4, 4, 4, 5]),
    ("kp", [3, 2, 2, 3, 5, 4]),
    ("sa", [5, 2, 6, 6, 0, 6]),
    ("ae", [6, 2, 8, 7, 0, 6]),
    ("qa", [5, 2, 6, 6, 0, 5]),
    ("kw", [4, 1, 5, 5, 0, 5]),
    ("br", [6, 3, 5, 6, 0, 5]),
    ("mx", [6, 3, 5, 5, 0, 4]),
    ("ar", [5, 2, 5, 5, 0, 4]),
    ("cl", [5, 2, 5, 6, 0, 5]),
    ("co", [5, 2, 4, 5, 0, 5]),
    ("ve", [4, 1, 3, 4, 0, 4]),
    ("cu", [3, 1, 2, 3, 0, 3]),
    ("ca", [8, 4, 8, 7, 0, 7]),
    ("au", [7, 3, 7, 6, 0, 7]),
    ("nz", [6, 2, 6, 6, 0, 6]),
    ("sg", [8, 6, 7, 5, 0, 7]),
    ("my", [6, 4, 5, 5, 0, 5]),
    ("th", [6, 3, 5, 5, 0, 5]),
    ("vn", [6, 2, 5, 5, 0, 5]),
    ("id", [6, 2, 5, 5, 0, 5]),
    ("ph", [5, 2, 5, 4, 0, 4]),
    ("eg", [5, 2, 4, 5, 0, 5]),
    ("za", [6, 2, 5, 5, 0, 5]),
    ("ng", [4, 1, 3, 3, 0, 4]),
    ("et", [3, 1, 2, 3, 0, 3]),
    ("dz", [4, 1, 3, 5, 0, 5]),
    ("ma", [5, 2, 4, 6, 0, 5]),
    ("kz", [5, 2, 5, 5, 0, 5]),
    ("uz", [4, 1, 4, 3, 0, 4]),
    ("gr", [6, 2, 5, 5, 0, 6]),
    ("pt", [6, 3, 5, 6, 0, 5]),
    ("ro", [6, 2, 5, 5, 0, 5]),
    ("iq", [3, 1, 3, 4, 0, 4]),
    ("sy", [3, 1, 2, 2, 0, 4]),
    ("af", [2, 1, 1, 2, 0, 3]),
    ("ye", [2, 1, 1, 2, 0, 3]),
    ("so", [1, 1, 1, 1, 0, 2]),
];
// share of each branch in the army multiplier, per step
const MIL_W: [f64; NB] = [0.012, 0.012, 0.015, 0.0, 0.0, 0.04];

pub fn bcount(b: usize) -> u8 {
    BRANCHES[b].techs.len() as u8
}
// steps up to 2026 (the rest are prospects)
pub fn bnow(b: usize) -> u8 {
    BRANCHES[b].techs.iter().filter(|t| t.year <= 2026).count() as u8
}
// the army multiplier research gives: 0.55 for a nation with nothing, ~1.3 for the frontier
pub fn mil_mult(l: &[u8; NB]) -> f64 {
    let mut m = 0.55;
    for b in 0..NB {
        m += MIL_W[b] * l[b] as f64;
    }
    // large models and beyond: targeting, drones, intelligence
    m + 0.015 * (l[B_AI] as f64 - 6.0).max(0.0)
}

impl Sim {
    fn start_levels(&self, o: u16) -> [u8; NB] {
        let iso = self.w.nations[o as usize].iso.as_str();
        if let Some(x) = START.iter().find(|x| x.0 == iso) {
            return x.1;
        }
        let w = (self.gdp_pc(o) / 40000.0).clamp(0.0, 1.0);
        let s = w.sqrt();
        let r = |v: f64, lo: u8, hi: u8| (v.round() as i64).clamp(lo as i64, hi as i64) as u8;
        let pc = self.gdp_pc(o);
        [
            r(1.0 + 7.0 * s, 1, 8),
            if pc > 30000.0 { 3 } else if pc > 8000.0 { 2 } else { 1 },
            r(1.0 + 6.0 * w.powf(0.6), 1, 7),
            r(1.0 + 5.0 * s, 1, 7),
            0,
            r(2.0 + 5.0 * w.powf(0.6), 2, 7),
        ]
    }
    // the priorities a government gives its branches: the economy first, arms as it spends on defence,
    // the bomb only for those that have it or are on the road to it
    fn default_pri(&self, o: u16, l: &[u8; NB]) -> [u8; NB] {
        let def = self.bud(o).map(|b| b.spend[0]).unwrap_or(2.0);
        let nuke = if l[B_NUKE] >= 2 { 1 } else if l[B_NUKE] == 1 { 2 } else { 0 };
        let micro = if l[B_MICRO] >= 4 { 2 } else { 1 };
        [3, micro, 3, 2, nuke, if def > 3.0 { 3 } else if def > 1.5 { 2 } else { 1 }]
    }
    // every nation's research at its 2026 level (also for saves made before research existed); its army
    // multiplier is applied on top of what the nation already had
    pub fn research_init(&mut self) {
        let n = self.w.nations.len();
        if self.g.res.len() >= n {
            return;
        }
        let from = self.g.res.len();
        self.g.res.resize(n, Res::default());
        for o in from..n {
            let o = o as u16;
            let l = self.start_levels(o);
            let pri = self.default_pri(o, &l);
            let m = mil_mult(&l);
            self.g.nat[o as usize].tech = (self.g.nat[o as usize].tech + m - 1.0).max(0.3);
            self.g.res[o as usize] = Res { lvl: l, lvl0: l, pts: [0.0; NB], pri, mt: m, rd0: 0.0, sci0: 0.0 };
            self.rd_anchor(o);
        }
    }
    // the R&D of the start: the country's real figure, and its science spending then
    fn rd_anchor(&mut self, o: u16) {
        let iso = self.w.nations[o as usize].iso.clone();
        let w = (self.gdp_pc(o) / 40000.0).clamp(0.0, 1.0);
        let sci = self.bud(o).map(|b| b.g(5)).unwrap_or(0.0);
        let r = &mut self.g.res[o as usize];
        if r.rd0 <= 0.0 {
            r.rd0 = GERD.iter().find(|x| x.0 == iso).map(|x| x.1).unwrap_or((0.1 + 2.0 * w).min(2.0));
        }
        if r.sci0 <= 0.0 {
            r.sci0 = sci;
        }
    }
    // research money a month ($ millions): the country's R&D of the start (state and business) plus what the
    // state now spends on science beyond what it did then, by the skill of the people as against the start
    pub fn rd_month(&self, o: u16) -> f64 {
        let (Some(b), Some(r)) = (self.bud(o), self.g.res.get(o as usize)) else { return 0.0 };
        let pct = (r.rd0 + (b.g(5) - r.sci0) * 0.85).max(0.02);
        self.income(o) * pct / 100.0 * b.human.clamp(0.5, 1.5) / 12.0
    }
    // the share of the world economy that has done step `k` (0-based) of branch `b`
    fn world_share(&self, b: usize, k: u8) -> f64 {
        let (mut has, mut all) = (0.0, 0.0);
        for o in self.nations() {
            let g = self.income(o).max(0.0);
            all += g;
            if self.g.res.get(o as usize).map_or(false, |r| r.lvl[b] > k) {
                has += g;
            }
        }
        if all > 0.0 { has / all } else { 0.0 }
    }
    // what the next step of branch `b` costs this nation ($ millions), and what it needs first
    pub fn tech_price(&self, o: u16, b: usize) -> Option<f64> {
        let r = self.g.res.get(o as usize)?;
        let k = r.lvl[b];
        let t = BRANCHES[b].techs.get(k as usize)?;
        Some(t.cost * 1000.0 * (1.0 - 0.6 * self.world_share(b, k)))
    }
    pub fn tech_blocked(&self, o: u16, b: usize) -> Option<(usize, u8)> {
        let r = self.g.res.get(o as usize)?;
        let t = BRANCHES[b].techs.get(r.lvl[b] as usize)?;
        t.req.filter(|&(rb, rl)| r.lvl[rb] < rl)
    }
    // the money split among the branches that can go on, by priority
    fn rd_split(&self, o: u16, money: f64) -> [f64; NB] {
        let mut out = [0.0; NB];
        let Some(r) = self.g.res.get(o as usize) else { return out };
        let open: Vec<usize> = (0..NB).filter(|&b| r.lvl[b] < bcount(b) && self.tech_blocked(o, b).is_none() && r.pri[b] > 0).collect();
        let sum: f64 = open.iter().map(|&b| r.pri[b] as f64).sum();
        if sum > 0.0 {
            for &b in &open {
                out[b] = money * r.pri[b] as f64 / sum;
            }
        }
        out
    }
    // a month of research for every nation
    pub fn research_month(&mut self) {
        self.research_init();
        for o in self.nations() {
            if self.g.res[o as usize].rd0 <= 0.0 || self.g.res[o as usize].sci0 <= 0.0 {
                self.rd_anchor(o);
            }
        }
        let me = self.g.player;
        for o in self.nations() {
            if o != me && self.g.res[o as usize].pts == [0.0; NB] && self.g.res[o as usize].pri == [0; NB] {
                let l = self.g.res[o as usize].lvl;
                self.g.res[o as usize].pri = self.default_pri(o, &l);
            }
            let split = self.rd_split(o, self.rd_month(o));
            self.research_add(o, split);
        }
    }
    // points into the branches; steps done when paid for
    pub fn research_add(&mut self, o: u16, split: [f64; NB]) {
        for b in 0..NB {
            if split[b] <= 0.0 {
                continue;
            }
            self.g.res[o as usize].pts[b] += split[b];
            if let Some(price) = self.tech_price(o, b) {
                if self.g.res[o as usize].pts[b] >= price && self.tech_blocked(o, b).is_none() {
                    self.g.res[o as usize].pts[b] -= price;
                    self.tech_done(o, b);
                }
            }
        }
    }
    // a step done: productivity, energy, the army, the world's reaction
    fn tech_done(&mut self, o: u16, b: usize) {
        let k = self.g.res[o as usize].lvl[b] as usize;
        self.g.res[o as usize].lvl[b] += 1;
        let tech = &BRANCHES[b].techs[k];
        let first = self.world_share(b, k as u8) <= self.share_of_world(o) + 1e-9;
        let gain = match b {
            B_IND => 0.015,
            B_MICRO => 0.008,
            B_AI => if k >= 6 { 0.015 } else { 0.008 },
            B_EN => 0.005,
            _ => 0.0,
        };
        if gain > 0.0 {
            if let Some(mut bud) = self.bud(o).cloned() {
                bud.tfp *= 1.0 + gain;
                self.set_bud(o, bud);
            }
        }
        let l = self.g.res[o as usize].lvl;
        let m = mil_mult(&l);
        let n = &mut self.g.nat[o as usize];
        n.tech = (n.tech + m - self.g.res[o as usize].mt).max(0.3);
        self.g.res[o as usize].mt = m;
        let me = self.g.player;
        if o == me {
            let s = format!("Исследование завершено: {} ({})", tech.name, BRANCHES[b].name);
            self.add_log(s.clone());
            self.toast(s);
        } else if b == B_NUKE && k <= 1 {
            let s = if k == 1 { format!("{} провела ядерное испытание: у страны есть атомная бомба", self.nm(o)) } else { format!("{} начала обогащать уран для оружия", self.nm(o)) };
            self.add_log(s.clone());
            self.toast(s);
        } else if first {
            let s = format!("{} первой в мире освоила: {}", self.nm(o), tech.name);
            self.add_log(s);
        }
    }
    // the energy steps taken since the start: ~8 % less paid for imported fuel each
    pub fn energy_relief(&self, o: u16) -> f64 {
        match self.g.res.get(o as usize) {
            Some(r) => 0.92f64.powi(r.lvl[B_EN] as i32 - r.lvl0[B_EN] as i32),
            None => 1.0,
        }
    }
    pub fn has_bomb(&self, o: u16) -> bool {
        self.g.res.get(o as usize).map_or(false, |r| r.lvl[B_NUKE] >= 2)
    }
    // how the world sees a nation's new steps toward the bomb (points of view)
    pub fn nuke_penalty(&self, o: u16) -> f64 {
        match self.g.res.get(o as usize) {
            Some(r) => -12.0 * (r.lvl[B_NUKE] as f64 - r.lvl0[B_NUKE] as f64).max(0.0),
            None => 0.0,
        }
    }
    // the player's commands: "rpri" branch ±1
    pub fn research_cmd(&mut self, b: usize, d: i64) {
        self.research_init();
        let p = self.g.player as usize;
        if b < NB {
            let v = (self.g.res[p].pri[b] as i64 + d).clamp(0, 3) as u8;
            self.g.res[p].pri[b] = v;
        }
    }
    // a crash programme: money from the treasury straight into the branches, by priority
    pub fn research_grant(&mut self, money: f64) {
        self.research_init();
        let p = self.g.player;
        let split = self.rd_split(p, money);
        self.research_add(p, split);
    }
}
