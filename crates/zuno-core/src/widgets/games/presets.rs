//! Starting points for popular games. Names are the games' own terms and every value stays
//! editable. Reminders that need a date only the player knows (rotating modes, passes, events)
//! start switched off with a placeholder date. Energy figures are the ones of a high-level account;
//! a game whose rate is not known for certain gets a daily reminder instead of a wrong timer.

use super::{Game, Goal, Region, Reminder, Schedule, time::date_of};

pub struct Preset {
    pub id: &'static str,
    pub name: &'static str,
    pub short: &'static str,
    accent: &'static str,
    daily_reset: u32,
    /// 0 = Monday.
    weekly_day: u8,
    reminders: &'static [Start],
}

/// A reminder the preset starts with.
struct Start {
    name: &'static str,
    when: When,
    /// 0: a plain check.
    target: u32,
    unit: &'static str,
}

enum When {
    Energy { cap: u32, minutes: u32, stored_cap: u32, stored_minutes: u32 },
    Daily,
    Weekly,
    Every(u32),
    Pass,
    Event,
}

const fn energy(name: &'static str, cap: u32, minutes: u32, stored_cap: u32, stored_minutes: u32) -> Start {
    Start { name, when: When::Energy { cap, minutes, stored_cap, stored_minutes }, target: 0, unit: "" }
}

const fn daily(name: &'static str, target: u32, unit: &'static str) -> Start {
    Start { name, when: When::Daily, target, unit }
}

const fn weekly(name: &'static str, target: u32, unit: &'static str) -> Start {
    Start { name, when: When::Weekly, target, unit }
}

const fn every(name: &'static str, days: u32, target: u32, unit: &'static str) -> Start {
    Start { name, when: When::Every(days), target, unit }
}

const fn pass(name: &'static str) -> Start {
    Start { name, when: When::Pass, target: 0, unit: "" }
}

const fn event(name: &'static str, target: u32, unit: &'static str) -> Start {
    Start { name, when: When::Event, target, unit }
}

/// The games with energy first, then live services.
pub const PRESETS: [Preset; 54] = [
    Preset {
        id: "wuwa",
        name: "Wuthering Waves",
        short: "WW",
        accent: "#0D9488",
        daily_reset: 4 * 60,
        weekly_day: 0,
        reminders: &[
            energy("Waveplates", 240, 6, 480, 12),
            daily("Daily activity", 100, ""),
            weekly("Weekly bosses", 3, ""),
            every("Tower of Adversity", 28, 30, "stars"),
            event("Limited event", 6, "stages"),
        ],
    },
    Preset {
        id: "zzz",
        name: "Zenless Zone Zero",
        short: "ZZZ",
        accent: "#CA8A04",
        daily_reset: 4 * 60,
        weekly_day: 0,
        reminders: &[
            energy("Battery Charge", 240, 6, 0, 0),
            daily("Engagement", 400, ""),
            every("Shiyu Defense", 14, 0, ""),
            pass("Inter-Knot Membership"),
        ],
    },
    Preset {
        id: "hsr",
        name: "Honkai: Star Rail",
        short: "HSR",
        accent: "#7C3AED",
        daily_reset: 4 * 60,
        weekly_day: 0,
        reminders: &[
            energy("Trailblaze Power", 300, 6, 2400, 18),
            daily("Daily Training", 500, ""),
            weekly("Echo of War", 3, ""),
            every("Pure Fiction", 42, 36, "stars"),
            pass("Express Supply Pass"),
            event("Version event", 6, "stages"),
        ],
    },
    Preset {
        id: "nte",
        name: "Neverness to Everness",
        short: "NTE",
        accent: "#DB2777",
        daily_reset: 5 * 60,
        weekly_day: 0,
        reminders: &[energy("Stamina", 240, 6, 0, 0), daily("Daily commissions", 4, ""), event("Limited event", 0, "")],
    },
    Preset {
        id: "genshin",
        name: "Genshin Impact",
        short: "GI",
        accent: "#3B82F6",
        daily_reset: 4 * 60,
        weekly_day: 0,
        reminders: &[
            energy("Original Resin", 200, 8, 0, 0),
            daily("Daily Commissions", 4, ""),
            weekly("Trounce Domains", 3, ""),
            every("Spiral Abyss", 30, 36, "stars"),
            pass("Blessing of the Welkin Moon"),
            event("Version event", 0, ""),
        ],
    },
    Preset {
        id: "honkai3",
        name: "Honkai Impact 3rd",
        short: "HI3",
        accent: "#0EA5E9",
        daily_reset: 4 * 60,
        weekly_day: 0,
        reminders: &[
            energy("Stamina", 168, 6, 0, 0),
            daily("Daily missions", 600, ""),
            weekly("Memorial Arena", 3, ""),
            weekly("Elysian Realm", 0, ""),
            event("Version event", 0, ""),
        ],
    },
    Preset {
        id: "arknights",
        name: "Arknights",
        short: "AK",
        accent: "#475569",
        daily_reset: 4 * 60,
        weekly_day: 0,
        reminders: &[
            energy("Sanity", 135, 6, 0, 0),
            daily("Daily missions", 0, ""),
            weekly("Annihilation", 0, ""),
            weekly("Weekly missions", 0, ""),
            pass("Monthly Card"),
            event("Side story", 0, ""),
        ],
    },
    Preset {
        id: "endfield",
        name: "Arknights: Endfield",
        short: "AKE",
        accent: "#A16207",
        daily_reset: 4 * 60,
        weekly_day: 0,
        reminders: &[
            daily("Spend Sanity", 0, ""),
            daily("Daily missions", 0, ""),
            weekly("Weekly missions", 0, ""),
            event("Version event", 0, ""),
        ],
    },
    Preset {
        id: "bluearchive",
        name: "Blue Archive",
        short: "BA",
        accent: "#2563EB",
        daily_reset: 4 * 60,
        weekly_day: 0,
        reminders: &[
            energy("AP", 240, 6, 0, 0),
            daily("Daily tasks", 0, ""),
            daily("Tactical Challenge", 5, ""),
            weekly("Weekly tasks", 0, ""),
            event("Total Assault", 0, ""),
            event("Story event", 0, ""),
        ],
    },
    Preset {
        id: "azurlane",
        name: "Azur Lane",
        short: "AL",
        accent: "#1D4ED8",
        daily_reset: 0,
        weekly_day: 0,
        reminders: &[
            daily("Daily missions", 0, ""),
            daily("Daily raid", 3, ""),
            weekly("Weekly missions", 0, ""),
            event("Limited event", 0, ""),
        ],
    },
    Preset {
        id: "fgo",
        name: "Fate/Grand Order",
        short: "FGO",
        accent: "#B45309",
        daily_reset: 4 * 60,
        weekly_day: 0,
        reminders: &[
            energy("AP", 144, 5, 0, 0),
            daily("Daily quests", 0, ""),
            weekly("Master Missions", 0, ""),
            event("Limited event", 0, ""),
        ],
    },
    Preset {
        id: "nikke",
        name: "NIKKE",
        short: "NK",
        accent: "#DC2626",
        daily_reset: 5 * 60,
        weekly_day: 0,
        reminders: &[
            daily("Daily missions", 0, ""),
            daily("Interception", 3, ""),
            daily("Outpost defense rewards", 0, ""),
            weekly("Weekly missions", 0, ""),
            event("Story event", 0, ""),
        ],
    },
    Preset {
        id: "reverse1999",
        name: "Reverse: 1999",
        short: "R99",
        accent: "#92400E",
        daily_reset: 5 * 60,
        weekly_day: 0,
        reminders: &[
            energy("Activity", 240, 6, 0, 0),
            daily("Daily tasks", 0, ""),
            weekly("Weekly tasks", 0, ""),
            every("Limbo", 14, 0, ""),
            pass("Roaring Month"),
            event("Version event", 0, ""),
        ],
    },
    Preset {
        id: "pgr",
        name: "Punishing: Gray Raven",
        short: "PGR",
        accent: "#B91C1C",
        daily_reset: 5 * 60,
        weekly_day: 0,
        reminders: &[
            daily("Spend Serum", 0, ""),
            daily("Daily missions", 0, ""),
            weekly("Warzone", 0, ""),
            weekly("Phantom Pain Cage", 0, ""),
            event("Version event", 0, ""),
        ],
    },
    Preset {
        id: "limbus",
        name: "Limbus Company",
        short: "LCB",
        accent: "#991B1B",
        daily_reset: 6 * 60,
        weekly_day: 3,
        reminders: &[
            daily("Spend Enkephalin", 0, ""),
            daily("Daily missions", 0, ""),
            weekly("Mirror Dungeon", 3, ""),
            weekly("Weekly missions", 0, ""),
            event("Limbus Pass season", 0, ""),
        ],
    },
    Preset {
        id: "gfl2",
        name: "Girls' Frontline 2: Exilium",
        short: "GFL2",
        accent: "#C2410C",
        daily_reset: 5 * 60,
        weekly_day: 0,
        reminders: &[
            energy("Intelligence Puzzles", 180, 5, 0, 0),
            daily("Daily missions", 0, ""),
            weekly("Weekly missions", 0, ""),
            every("Gunsmoke Frontline", 14, 0, ""),
            event("Story event", 0, ""),
        ],
    },
    Preset {
        id: "umamusume",
        name: "Umamusume: Pretty Derby",
        short: "UMA",
        accent: "#DB2777",
        daily_reset: 5 * 60,
        weekly_day: 0,
        reminders: &[
            energy("Training Points", 100, 10, 0, 0),
            energy("Racing Points", 5, 120, 0, 0),
            daily("Daily missions", 0, ""),
            daily("Daily races", 3, ""),
            event("Champions Meeting", 0, ""),
            event("Story event", 0, ""),
        ],
    },
    Preset {
        id: "infinitynikki",
        name: "Infinity Nikki",
        short: "IN",
        accent: "#EC4899",
        daily_reset: 4 * 60,
        weekly_day: 0,
        reminders: &[
            energy("Vital Energy", 350, 5, 0, 0),
            daily("Daily Wishes", 500, ""),
            weekly("Realm of the Dark", 0, ""),
            every("Mira Crown", 14, 0, ""),
            pass("Heartfelt Gift"),
            event("Version event", 0, ""),
        ],
    },
    Preset {
        id: "tof",
        name: "Tower of Fantasy",
        short: "ToF",
        accent: "#0891B2",
        daily_reset: 5 * 60,
        weekly_day: 0,
        reminders: &[
            energy("Vitality", 180, 8, 0, 0),
            daily("Bounty missions", 4, ""),
            daily("Activity", 100, ""),
            weekly("Joint Operation", 0, ""),
            event("Version event", 0, ""),
        ],
    },
    Preset {
        id: "p5x",
        name: "Persona 5: The Phantom X",
        short: "P5X",
        accent: "#E11D48",
        daily_reset: 5 * 60,
        weekly_day: 0,
        reminders: &[
            energy("Stamina", 240, 6, 0, 0),
            daily("Daily tasks", 0, ""),
            weekly("Weekly tasks", 0, ""),
            event("Limited event", 0, ""),
        ],
    },
    Preset {
        id: "lovedeepspace",
        name: "Love and Deepspace",
        short: "L&D",
        accent: "#6366F1",
        daily_reset: 5 * 60,
        weekly_day: 0,
        reminders: &[
            energy("Stamina", 120, 6, 0, 0),
            daily("Daily Agenda", 100, ""),
            weekly("Weekly Agenda", 0, ""),
            every("Hunter Contest", 14, 0, ""),
            pass("Aurum Pass"),
            event("Limited event", 0, ""),
        ],
    },
    Preset {
        id: "pathtonowhere",
        name: "Path to Nowhere",
        short: "PtN",
        accent: "#7F1D1D",
        daily_reset: 5 * 60,
        weekly_day: 0,
        reminders: &[
            daily("Spend stamina", 0, ""),
            daily("Daily tasks", 0, ""),
            weekly("Weekly tasks", 0, ""),
            event("Limited event", 0, ""),
        ],
    },
    Preset {
        id: "afkjourney",
        name: "AFK Journey",
        short: "AFKJ",
        accent: "#65A30D",
        daily_reset: 0,
        weekly_day: 0,
        reminders: &[
            daily("Collect AFK rewards", 0, ""),
            daily("Daily quests", 100, ""),
            daily("Dream Realm", 0, ""),
            weekly("Weekly quests", 0, ""),
            event("Season event", 0, ""),
        ],
    },
    Preset {
        id: "epicseven",
        name: "Epic Seven",
        short: "E7",
        accent: "#9333EA",
        daily_reset: 3 * 60,
        weekly_day: 0,
        reminders: &[
            daily("Daily missions", 0, ""),
            daily("Arena", 0, ""),
            weekly("Weekly missions", 0, ""),
            weekly("Guild war", 0, ""),
            event("Side story", 0, ""),
        ],
    },
    Preset {
        id: "ptcgp",
        name: "Pokémon TCG Pocket",
        short: "PTCG",
        accent: "#EAB308",
        daily_reset: 6 * 60,
        weekly_day: 0,
        reminders: &[
            energy("Booster packs", 2, 720, 0, 0),
            daily("Daily missions", 0, ""),
            daily("Wonder Pick", 0, ""),
            event("Drop event", 0, ""),
        ],
    },
    Preset {
        id: "pokemongo",
        name: "Pokémon GO",
        short: "PoGO",
        accent: "#EF4444",
        daily_reset: 0,
        weekly_day: 0,
        reminders: &[
            daily("First catch of the day", 0, ""),
            daily("First PokéStop of the day", 0, ""),
            daily("Free Raid Pass", 0, ""),
            weekly("Adventure Sync rewards", 0, ""),
            event("Community Day", 0, ""),
        ],
    },
    Preset {
        id: "marvelsnap",
        name: "MARVEL SNAP",
        short: "SNAP",
        accent: "#7C2D12",
        daily_reset: 0,
        weekly_day: 1,
        reminders: &[
            daily("Daily missions", 0, ""),
            weekly("Weekly missions", 25, ""),
            pass("Season Pass"),
            event("Limited mode", 0, ""),
        ],
    },
    Preset {
        id: "hearthstone",
        name: "Hearthstone",
        short: "HS",
        accent: "#B45309",
        daily_reset: 0,
        weekly_day: 0,
        reminders: &[
            daily("Daily quest", 0, ""),
            weekly("Weekly quests", 3, ""),
            weekly("Tavern Brawl", 0, ""),
            event("Rewards Track season", 0, ""),
        ],
    },
    Preset {
        id: "mtgarena",
        name: "Magic: The Gathering Arena",
        short: "MTGA",
        accent: "#EA580C",
        daily_reset: 0,
        weekly_day: 6,
        reminders: &[
            daily("Daily quest", 0, ""),
            daily("Daily wins", 4, ""),
            weekly("Weekly wins", 15, ""),
            pass("Ranked season"),
            event("Set Mastery", 0, ""),
        ],
    },
    Preset {
        id: "clashroyale",
        name: "Clash Royale",
        short: "CR",
        accent: "#2563EB",
        daily_reset: 0,
        weekly_day: 0,
        reminders: &[
            daily("Daily rewards", 0, ""),
            weekly("Clan War", 0, ""),
            pass("Pass Royale"),
            event("Challenge", 0, ""),
        ],
    },
    Preset {
        id: "brawlstars",
        name: "Brawl Stars",
        short: "BS",
        accent: "#F59E0B",
        daily_reset: 0,
        weekly_day: 0,
        reminders: &[
            daily("Daily quests", 0, ""),
            daily("Daily wins", 8, ""),
            weekly("Season quests", 0, ""),
            pass("Brawl Pass"),
            event("Limited event", 0, ""),
        ],
    },
    Preset {
        id: "sky",
        name: "Sky: Children of the Light",
        short: "SKY",
        accent: "#38BDF8",
        daily_reset: 0,
        weekly_day: 6,
        reminders: &[
            daily("Daily quests", 4, ""),
            daily("Daily candles", 0, ""),
            weekly("Eye of Eden", 0, ""),
            weekly("Traveling Spirit", 0, ""),
            event("Season", 0, ""),
        ],
    },
    Preset {
        id: "wow",
        name: "World of Warcraft",
        short: "WoW",
        accent: "#B7791F",
        daily_reset: 0,
        weekly_day: 1,
        reminders: &[
            daily("World quests", 0, ""),
            weekly("Great Vault", 8, "keys"),
            weekly("Raid lockout", 0, ""),
            weekly("Weekly quests", 0, ""),
            event("Season", 0, ""),
        ],
    },
    Preset {
        id: "ffxiv",
        name: "FINAL FANTASY XIV",
        short: "XIV",
        accent: "#1E40AF",
        daily_reset: 0,
        weekly_day: 1,
        reminders: &[
            daily("Duty Roulette", 0, ""),
            daily("Allied Society quests", 12, ""),
            weekly("Tomestones", 450, ""),
            weekly("Wondrous Tails", 9, "seals"),
            weekly("Custom Deliveries", 12, ""),
            event("Seasonal event", 0, ""),
        ],
    },
    Preset {
        id: "destiny2",
        name: "Destiny 2",
        short: "D2",
        accent: "#475569",
        daily_reset: 0,
        weekly_day: 1,
        reminders: &[
            daily("Daily focus", 0, ""),
            weekly("Pinnacle rewards", 0, ""),
            weekly("Raid", 0, ""),
            weekly("Dungeon", 0, ""),
            event("Season", 0, ""),
        ],
    },
    Preset {
        id: "diablo4",
        name: "Diablo IV",
        short: "D4",
        accent: "#991B1B",
        daily_reset: 0,
        weekly_day: 1,
        reminders: &[
            daily("Helltide", 0, ""),
            weekly("World Boss caches", 0, ""),
            weekly("Weekly dungeon", 0, ""),
            event("Season Journey", 0, ""),
        ],
    },
    Preset {
        id: "poe2",
        name: "Path of Exile 2",
        short: "PoE2",
        accent: "#78350F",
        daily_reset: 0,
        weekly_day: 0,
        reminders: &[event("League start", 0, ""), event("League end", 0, ""), daily("League mechanic", 0, "")],
    },
    Preset {
        id: "warframe",
        name: "Warframe",
        short: "WF",
        accent: "#0E7490",
        daily_reset: 0,
        weekly_day: 0,
        reminders: &[
            daily("Sortie", 3, "missions"),
            daily("Syndicate standing", 0, ""),
            daily("Steel Path incursions", 6, ""),
            weekly("Archon Hunt", 0, ""),
            weekly("Nightwave", 0, ""),
            weekly("Netracells", 5, ""),
            event("Prime Resurgence", 0, ""),
        ],
    },
    Preset {
        id: "lostark",
        name: "Lost Ark",
        short: "LA",
        accent: "#A16207",
        daily_reset: 0,
        weekly_day: 2,
        reminders: &[
            daily("Chaos Dungeon", 0, ""),
            daily("Guardian Raid", 0, ""),
            daily("Una's daily tasks", 3, ""),
            weekly("Weekly raids", 3, ""),
            weekly("Una's weekly tasks", 3, ""),
            event("Progression event", 0, ""),
        ],
    },
    Preset {
        id: "gw2",
        name: "Guild Wars 2",
        short: "GW2",
        accent: "#B91C1C",
        daily_reset: 0,
        weekly_day: 0,
        reminders: &[
            daily("Wizard's Vault daily", 0, ""),
            daily("Fractals", 0, ""),
            weekly("Wizard's Vault weekly", 0, ""),
            weekly("Raid clears", 0, ""),
            event("Festival", 0, ""),
        ],
    },
    Preset {
        id: "bdo",
        name: "Black Desert",
        short: "BDO",
        accent: "#334155",
        daily_reset: 0,
        weekly_day: 0,
        reminders: &[
            daily("Daily quests", 0, ""),
            daily("World boss", 0, ""),
            weekly("Weekly quests", 0, ""),
            weekly("Garmoth", 0, ""),
            event("Limited event", 0, ""),
        ],
    },
    Preset {
        id: "eso",
        name: "The Elder Scrolls Online",
        short: "ESO",
        accent: "#57534E",
        daily_reset: 0,
        weekly_day: 0,
        reminders: &[
            daily("Random dungeon", 0, ""),
            daily("Crafting writs", 7, ""),
            daily("Daily login", 0, ""),
            weekly("Trial quests", 0, ""),
            event("Golden Pursuit", 0, ""),
        ],
    },
    Preset {
        id: "eafc",
        name: "EA SPORTS FC",
        short: "FC",
        accent: "#16A34A",
        daily_reset: 0,
        weekly_day: 3,
        reminders: &[
            daily("Daily objectives", 0, ""),
            weekly("Rivals rewards", 0, ""),
            weekly("Champions Finals", 15, ""),
            event("Season", 0, ""),
            event("Promo", 0, ""),
        ],
    },
    Preset {
        id: "fortnite",
        name: "Fortnite",
        short: "FN",
        accent: "#7C3AED",
        daily_reset: 0,
        weekly_day: 3,
        reminders: &[
            daily("Daily quests", 3, ""),
            weekly("Weekly quests", 0, ""),
            pass("Fortnite Crew"),
            event("Battle Pass", 0, ""),
        ],
    },
    Preset {
        id: "cod",
        name: "Call of Duty",
        short: "CoD",
        accent: "#3F6212",
        daily_reset: 0,
        weekly_day: 3,
        reminders: &[
            daily("Daily challenges", 3, ""),
            weekly("Weekly challenges", 0, ""),
            event("Battle Pass", 0, ""),
            event("Limited event", 0, ""),
        ],
    },
    Preset {
        id: "valorant",
        name: "VALORANT",
        short: "VAL",
        accent: "#EF4444",
        daily_reset: 0,
        weekly_day: 0,
        reminders: &[
            daily("Daily checkpoints", 4, ""),
            weekly("Weekly missions", 3, ""),
            daily("Store rotation", 0, ""),
            event("Battle Pass", 0, ""),
        ],
    },
    Preset {
        id: "lol",
        name: "League of Legends",
        short: "LoL",
        accent: "#0F766E",
        daily_reset: 0,
        weekly_day: 0,
        reminders: &[
            daily("First win of the day", 0, ""),
            weekly("Weekly missions", 0, ""),
            event("Ranked split", 0, ""),
            event("Event pass", 0, ""),
        ],
    },
    Preset {
        id: "tft",
        name: "Teamfight Tactics",
        short: "TFT",
        accent: "#7E22CE",
        daily_reset: 0,
        weekly_day: 0,
        reminders: &[daily("First win of the day", 0, ""), weekly("Weekly missions", 0, ""), event("Set pass", 0, "")],
    },
    Preset {
        id: "apex",
        name: "Apex Legends",
        short: "APEX",
        accent: "#B91C1C",
        daily_reset: 0,
        weekly_day: 1,
        reminders: &[
            daily("Daily challenges", 3, ""),
            weekly("Weekly challenges", 0, ""),
            event("Ranked split", 0, ""),
            event("Battle Pass", 0, ""),
        ],
    },
    Preset {
        id: "overwatch",
        name: "Overwatch",
        short: "OW",
        accent: "#F97316",
        daily_reset: 0,
        weekly_day: 1,
        reminders: &[
            daily("Daily challenges", 3, ""),
            weekly("Weekly challenges", 0, ""),
            event("Battle Pass", 0, ""),
            event("Limited event", 0, ""),
        ],
    },
    Preset {
        id: "rocketleague",
        name: "Rocket League",
        short: "RL",
        accent: "#1D4ED8",
        daily_reset: 0,
        weekly_day: 2,
        reminders: &[
            daily("First win of the day", 0, ""),
            weekly("Weekly challenges", 3, ""),
            event("Rocket Pass", 0, ""),
            event("Tournament season", 0, ""),
        ],
    },
    Preset {
        id: "dbd",
        name: "Dead by Daylight",
        short: "DbD",
        accent: "#7F1D1D",
        daily_reset: 0,
        weekly_day: 0,
        reminders: &[
            daily("Daily ritual", 0, ""),
            weekly("Weekly quests", 0, ""),
            event("Rift", 0, ""),
            event("Limited event", 0, ""),
        ],
    },
    Preset {
        id: "roblox",
        name: "Roblox",
        short: "RBX",
        accent: "#374151",
        daily_reset: 0,
        weekly_day: 0,
        reminders: &[daily("Daily rewards", 0, ""), pass("Roblox Premium"), event("Limited event", 0, "")],
    },
    Preset {
        id: "minecraft",
        name: "Minecraft",
        short: "MC",
        accent: "#4D7C0F",
        daily_reset: 0,
        weekly_day: 0,
        reminders: &[pass("Realms subscription"), weekly("Server backup", 0, ""), event("Server event", 0, "")],
    },
];

pub fn find(id: &str) -> Option<&'static Preset> {
    PRESETS.iter().find(|p| p.id == id)
}

/// Presets whose name or short name contains `query` (all of them when it is blank).
pub fn search(query: &str) -> Vec<&'static Preset> {
    let needle = query.trim().to_lowercase();
    PRESETS
        .iter()
        .filter(|p| p.name.to_lowercase().contains(&needle) || p.short.to_lowercase().contains(&needle))
        .collect()
}

/// `name` without case, spaces, symbols and trademarks, to compare it with an installed app's.
fn plain(name: &str) -> String {
    name.chars().filter(|c| c.is_alphanumeric()).flat_map(char::to_lowercase).collect()
}

impl Preset {
    /// Whether `accent` is still the preset's own colour, not one taken from a picture or picked.
    pub fn has_accent(&self, accent: Option<&str>) -> bool {
        accent == Some(self.accent)
    }

    /// The preset's colour, `0xRRGGBB`.
    pub fn color(&self) -> u32 {
        u32::from_str_radix(&self.accent[1..], 16).unwrap_or_default()
    }

    /// Whether an installed app called `app` is this game.
    pub fn is_app(&self, app: &str) -> bool {
        plain(app) == plain(self.name)
    }

    /// A new game as of day number `today`, ready for `GameReminders::add_game`.
    pub fn build(&self, today: i64, region: Region) -> Game {
        let reminder = |start: &Start| {
            let schedule = match start.when {
                When::Energy { cap, minutes, stored_cap, stored_minutes } => {
                    Schedule::Energy { cap, minutes, stored_cap, stored_minutes }
                }
                When::Daily => Schedule::Daily,
                When::Weekly => Schedule::Weekly { day: None },
                When::Every(days) => Schedule::Every { days, next: date_of(today + i64::from(days)) },
                When::Pass => Schedule::Monthly { ends: date_of(today + 30) },
                When::Event => Schedule::Event { starts: None, ends: date_of(today + 20) },
            };
            Reminder {
                goal: (start.target > 0).then(|| Goal { target: start.target, unit: start.unit.into() }),
                enabled: !matches!(start.when, When::Every(_) | When::Pass | When::Event),
                ..Reminder::new(start.name, schedule)
            }
        };
        Game {
            name: self.name.into(),
            short: self.short.into(),
            preset: Some(self.id.into()),
            region,
            daily_reset: self.daily_reset,
            weekly_day: self.weekly_day,
            accent: Some(self.accent.into()),
            reminders: self.reminders.iter().map(reminder).collect(),
            ..Game::default()
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn presets_build_with_dated_reminders_switched_off() {
        for preset in &PRESETS {
            let game = preset.build(20_000, Region::Asia);
            assert!(game.reminders.iter().any(|r| r.enabled), "{}", preset.id);
            for r in &game.reminders {
                let dated =
                    matches!(r.schedule, Schedule::Every { .. } | Schedule::Monthly { .. } | Schedule::Event { .. });
                assert_eq!(r.enabled, !dated, "{}", r.name);
            }
            assert_ne!(preset.color(), 0, "{}", preset.id);
            assert_eq!(PRESETS.iter().filter(|p| p.id == preset.id).count(), 1, "{}", preset.id);
        }
        assert_eq!(find("hsr").unwrap().build(0, Region::Local).reminders.len(), 6);
        assert!(find("nope").is_none());
    }

    #[test]
    fn presets_are_found_by_name_and_match_installed_apps() {
        assert_eq!(search("zzz").iter().map(|p| p.id).collect::<Vec<_>>(), ["zzz"]);
        assert_eq!(search(" ").len(), PRESETS.len());
        assert!(find("hsr").unwrap().is_app("Honkai Star Rail"));
        assert!(find("marvelsnap").unwrap().is_app("MARVEL SNAP™"));
        assert!(!find("cod").unwrap().is_app("Call of Duty Launcher"));
    }
}
