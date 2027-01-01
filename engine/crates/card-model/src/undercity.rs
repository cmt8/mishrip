//! CR 309, 701.49, 727. The designation's abilities have no source.
//! Each room's ability instead belongs to one visit's command-zone card.
use super::*;
use alloc::vec;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[repr(u16)]
pub enum DungeonRoom {
    SecretEntrance,
    Forge,
    LostWell,
    Trap,
    Arena,
    Stash,
    Archives,
    Catacombs,
    Throne,
    CaveEntrance,
    GoblinLair,
    MineTunnels,
    Storeroom,
    DarkPool,
    FungiCavern,
    Temple,
    TrappedEntry,
    VeilsOfFear,
    SandfallCell,
    Oubliette,
    Cradle,
    YawningPortal,
    DungeonLevel,
    GoblinBazaar,
    TwistedCaverns,
    LostLevel,
    RunestoneCaverns,
    MuiralsGraveyard,
    DeepMines,
    Lair,
}
impl DungeonRoom {
    pub const ALL: [Self; 9] = [
        Self::SecretEntrance,
        Self::Forge,
        Self::LostWell,
        Self::Trap,
        Self::Arena,
        Self::Stash,
        Self::Archives,
        Self::Catacombs,
        Self::Throne,
    ];
    pub const TREASURE: &'static str = "c_a_treasure_sac";
    pub const SKELETON: &'static str = "b_4_1_skeleton_menace";

    pub fn ability(self) -> AbilityId {
        let dungeon = self.dungeon();
        AbilityId::printed(dungeon.card(), self as u16 - dungeon.entrance() as u16)
    }
    pub fn name(self) -> &'static str {
        match self {
            Self::SecretEntrance => "Secret Entrance",
            Self::Forge => "Forge",
            Self::LostWell => "Lost Well",
            Self::Trap => "Trap!",
            Self::Arena => "Arena",
            Self::Stash => "Stash",
            Self::Archives => "Archives",
            Self::Catacombs => "Catacombs",
            Self::Throne => "Throne of the Dead Three",
            Self::CaveEntrance => "Cave Entrance",
            Self::GoblinLair => "Goblin Lair",
            Self::MineTunnels => "Mine Tunnels",
            Self::Storeroom => "Storeroom",
            Self::DarkPool => "Dark Pool",
            Self::FungiCavern => "Fungi Cavern",
            Self::Temple => "Temple of Dumathoin",
            Self::TrappedEntry => "Trapped Entry",
            Self::VeilsOfFear => "Veils of Fear",
            Self::SandfallCell => "Sandfall Cell",
            Self::Oubliette => "Oubliette",
            Self::Cradle => "Cradle of the Death God",
            Self::YawningPortal => "Yawning Portal",
            Self::DungeonLevel => "Dungeon Level",
            Self::GoblinBazaar => "Goblin Bazaar",
            Self::TwistedCaverns => "Twisted Caverns",
            Self::LostLevel => "Lost Level",
            Self::RunestoneCaverns => "Runestone Caverns",
            Self::MuiralsGraveyard => "Muiral's Graveyard",
            Self::DeepMines => "Deep Mines",
            Self::Lair => "Mad Wizard's Lair",
        }
    }
    pub fn instruction(self) -> &'static str {
        match self {
            Self::SecretEntrance => {
                "Search for a basic land, reveal it, put it in hand and shuffle"
            }
            Self::Forge => "Put two +1/+1 counters on target creature",
            Self::LostWell => "Scry 2",
            Self::Trap => "Target player loses 5 life",
            Self::Arena => "Goad target creature",
            Self::Stash => "Create a Treasure",
            Self::Archives => "Draw a card",
            Self::Catacombs => "Create a 4/1 black Skeleton with menace",
            Self::CaveEntrance => "Scry 1",
            Self::GoblinLair => "Create a 1/1 red Goblin",
            Self::MineTunnels => "Create a Treasure",
            Self::Storeroom => "Put a +1/+1 counter on target creature",
            Self::DarkPool => "Each opponent loses 1 life and you gain 1 life",
            Self::FungiCavern => "Target creature gets -4/-0 until your next turn",
            Self::Temple => "Draw a card",
            Self::TrappedEntry => "Each player loses 1 life",
            Self::VeilsOfFear => "Each player discards a card or loses 2 life",
            Self::SandfallCell => {
                "Each player sacrifices a creature, artifact or land or loses 2 life"
            }
            Self::Oubliette => "Discard a card and sacrifice a creature, an artifact and a land",
            Self::Cradle => "Create The Atropal, a legendary 4/4 black God Horror with deathtouch",
            Self::YawningPortal => "Gain 1 life",
            Self::DungeonLevel => "Scry 1",
            Self::GoblinBazaar => "Create a Treasure",
            Self::TwistedCaverns => "Target creature can’t attack until your next turn",
            Self::LostLevel => "Scry 2",
            Self::RunestoneCaverns => "Exile your top two cards and you may play them now",
            Self::MuiralsGraveyard => "Create two 1/1 black Skeletons",
            Self::DeepMines => "Scry 3",
            Self::Lair => "Draw and reveal three cards and you may cast one for free",
            Self::Throne => {
                "Reveal ten cards, put a creature into play with three +1/+1 counters and hexproof until your next turn, then shuffle"
            }
        }
    }
    pub fn exits(self) -> &'static [Self] {
        use UndercityRoom::*;
        match self {
            SecretEntrance => &[Forge, LostWell],
            Forge => &[Trap, Arena],
            LostWell => &[Arena, Stash],
            Trap => &[Archives],
            Arena => &[Archives, Catacombs],
            Stash => &[Catacombs],
            Archives | Catacombs => &[Throne],
            Throne => &[],
            CaveEntrance => &[GoblinLair, MineTunnels],
            GoblinLair => &[Storeroom, DarkPool],
            MineTunnels => &[DarkPool, FungiCavern],
            Storeroom => &[Temple],
            DarkPool => &[Temple],
            FungiCavern => &[Temple],
            Temple => &[],
            TrappedEntry => &[VeilsOfFear, Oubliette],
            VeilsOfFear => &[SandfallCell],
            SandfallCell => &[Cradle],
            Oubliette => &[Cradle],
            Cradle => &[],
            YawningPortal => &[DungeonLevel],
            DungeonLevel => &[GoblinBazaar, TwistedCaverns],
            GoblinBazaar => &[LostLevel],
            TwistedCaverns => &[LostLevel],
            LostLevel => &[RunestoneCaverns, MuiralsGraveyard],
            RunestoneCaverns => &[DeepMines],
            MuiralsGraveyard => &[DeepMines],
            DeepMines => &[Lair],
            Lair => &[],
        }
    }
    fn instructions(self) -> AbilityDef {
        use UndercityRoom::*;
        let (target, effect) = match self {
            SecretEntrance => (
                None,
                Effect::ChooseCards {
                    who: PlayerRef::You,
                    from: CardZone::Library,
                    cards: vec![Selector {
                        types: vec![CardType::Land],
                        supertypes: vec![Supertype::Basic],
                        ..Default::default()
                    }],
                    count: Amount::Fixed(1),
                    must: false,
                    to: CardDest::Hand,
                    reveal: true,
                    shuffle: true,
                    optional: false,
                    share_land_type: false,
                    selection: None,
                    by: Picker::Owner,
                    shown: HandShown::No,
                    search_also: Vec::new(),
                    from_all: false,
                    gain_control: false,
                },
            ),
            Forge => (
                Some(TargetFilter::Creature),
                Effect::PutCounters {
                    what: ObjRef::Target(0),
                    kind: CounterKind::PlusOne,
                    count: Amount::Fixed(2),
                },
            ),
            LostWell => (
                None,
                Effect::Scry {
                    who: PlayerRef::You,
                    amount: Amount::Fixed(2),
                },
            ),
            Trap => (
                Some(TargetFilter::Player),
                Effect::LoseLife {
                    who: PlayerRef::Target(0),
                    amount: Amount::Fixed(5),
                },
            ),
            Arena => (
                Some(TargetFilter::Creature),
                Effect::Goad {
                    what: ObjRef::Target(0),
                },
            ),
            Archives => (
                None,
                Effect::Draw {
                    who: PlayerRef::You,
                    amount: Amount::Fixed(1),
                },
            ),
            Stash | Catacombs => (
                None,
                Effect::CreateToken {
                    token: if self == Stash {
                        Self::TREASURE
                    } else {
                        Self::SKELETON
                    }
                    .into(),
                    count: Amount::Fixed(1),
                    who: PlayerRef::You,
                },
            ),
            CaveEntrance | DungeonLevel | LostLevel | DeepMines => (
                None,
                Effect::Scry {
                    who: PlayerRef::You,
                    amount: Amount::Fixed(match self {
                        LostLevel => 2,
                        DeepMines => 3,
                        _ => 1,
                    }),
                },
            ),
            GoblinLair | MineTunnels | GoblinBazaar | MuiralsGraveyard | Cradle => (
                None,
                Effect::CreateToken {
                    token: match self {
                        GoblinLair => "r_1_1_goblin",
                        MuiralsGraveyard => "b_1_1_skeleton",
                        Cradle => "the_atropal",
                        _ => Self::TREASURE,
                    }
                    .into(),
                    count: Amount::Fixed(if self == MuiralsGraveyard { 2 } else { 1 }),
                    who: PlayerRef::You,
                },
            ),
            Storeroom => (
                Some(TargetFilter::Creature),
                Effect::PutCounters {
                    what: ObjRef::Target(0),
                    kind: CounterKind::PlusOne,
                    count: Amount::Fixed(1),
                },
            ),
            DarkPool => (
                None,
                Effect::Seq(vec![
                    Effect::LoseLife {
                        who: PlayerRef::EachOpponent,
                        amount: Amount::Fixed(1),
                    },
                    Effect::GainLife {
                        who: PlayerRef::You,
                        amount: Amount::Fixed(1),
                    },
                ]),
            ),
            FungiCavern => (
                Some(TargetFilter::Creature),
                Effect::ApplyUntil {
                    what: ObjRef::Target(0),
                    effects: vec![ContinuousEffect::ModifyPT(-4, 0)],
                    until: EffectBoundary::YourNextTurn,
                },
            ),
            Temple => (
                None,
                Effect::Draw {
                    who: PlayerRef::You,
                    amount: Amount::Fixed(1),
                },
            ),
            TrappedEntry => (
                None,
                Effect::LoseLife {
                    who: PlayerRef::Each,
                    amount: Amount::Fixed(1),
                },
            ),
            VeilsOfFear => (None, Effect::DungeonAction(DungeonAction::Veils)),
            SandfallCell => (None, Effect::DungeonAction(DungeonAction::Sandfall)),
            Oubliette => (
                None,
                Effect::Seq(vec![
                    Effect::Discard {
                        who: PlayerRef::You,
                        amount: Amount::Fixed(1),
                        cards: Vec::new(),
                        by: Picker::Owner,
                        shown: HandShown::No,
                        unless: Vec::new(),
                    },
                    Effect::DungeonAction(DungeonAction::OublietteSacrifices),
                ]),
            ),
            YawningPortal => (
                None,
                Effect::GainLife {
                    who: PlayerRef::You,
                    amount: Amount::Fixed(1),
                },
            ),
            TwistedCaverns => (
                Some(TargetFilter::Creature),
                Effect::Lasting {
                    abilities: vec![0],
                    about: Some(ObjRef::Target(0)),
                    while_source: false,
                    until_end_of_turn: false,
                    until_your_next_turn: false,
                    until_your_turn_begins: true,
                    until_your_next_end_step: false,
                },
            ),
            RunestoneCaverns => (
                None,
                Effect::Seq(vec![
                    Effect::Note(Box::new(Effect::ExileTop {
                        who: PlayerRef::You,
                        count: Amount::Fixed(2),
                    })),
                    Effect::PlayNow {
                        from: PlaySource::Objects(ObjRef::Noted),
                        cast_only: false,
                        spells: Vec::new(),
                        free: false,
                        optional: true,
                        count: None,
                    },
                ]),
            ),
            Lair => (None, Effect::DungeonAction(DungeonAction::DrawThreeAndCast)),
            Throne => (
                None,
                Effect::Seq(vec![
                    Effect::Note(Box::new(Effect::Dig {
                        who: PlayerRef::You,
                        count: Amount::Fixed(10),
                        reveal: true,
                        take: Take::Exactly(1),
                        cards: vec![Selector {
                            types: vec![CardType::Creature],
                            ..Default::default()
                        }],
                        to: CardDest::BattlefieldWithCounters {
                            tapped: false,
                            kind: CounterKind::PlusOne,
                            number: 3,
                        },
                        note_revealed: false,
                        attach_equipment: false,
                        entry_counters: None,
                        reveal_taken: false,
                        rest: CardDest::Stay,
                        rest_random: false,
                    })),
                    Effect::ApplyUntil {
                        what: ObjRef::Noted,
                        effects: vec![ContinuousEffect::AddKeywords(vec![Keyword::Hexproof])],
                        until: EffectBoundary::YourNextTurn,
                    },
                    Effect::Shuffle {
                        who: PlayerRef::You,
                    },
                ]),
            ),
        };
        triggered(Trigger::EnterRoom(self), target, effect)
    }
}

fn triggered(when: Trigger, target: Option<TargetFilter>, effect: Effect) -> AbilityDef {
    AbilityDef::Triggered {
        when,
        intervening_if: None,
        body: Body::Effect(Mode {
            targets: target.into_iter().collect(),
            groups: Vec::new(),
            effect,
        }),
        once_each_turn: false,
    }
}

#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub(super) struct InitiativeText(pub Box<CardDef>);
impl Default for InitiativeText {
    fn default() -> Self {
        Self(Box::new(CardDef {
            name: "The initiative".into(),
            abilities: vec![
                triggered(Trigger::InitiativeTaken, None, Effect::VentureUndercity),
                triggered(Trigger::InitiativeUpkeep, None, Effect::VentureUndercity),
                triggered(
                    Trigger::InitiativeCombatDamage,
                    None,
                    Effect::TakeInitiative {
                        who: PlayerRef::TriggeringPlayer,
                    },
                ),
            ],
            ..Default::default()
        }))
    }
}
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub(super) struct UndercityText(pub Box<CardDef>);
impl Default for UndercityText {
    fn default() -> Self {
        Self(Box::new(CardDef {
            name: "Undercity".into(),
            abilities: UndercityRoom::ALL
                .into_iter()
                .map(UndercityRoom::instructions)
                .collect(),
            ..Default::default()
        }))
    }
}

/// CR 309.2, 701.49. These are rules objects outside the deck.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum Dungeon {
    Undercity,
    LostMine,
    Tomb,
    MadMage,
}
impl Dungeon {
    pub fn name(self) -> &'static str {
        match self {
            Self::Undercity => "Undercity",
            Self::LostMine => "Lost Mine of Phandelver",
            Self::Tomb => "Tomb of Annihilation",
            Self::MadMage => "Dungeon of the Mad Mage",
        }
    }
    pub fn card(self) -> CardDefId {
        match self {
            Self::Undercity => CardDefId::UNDERCITY,
            Self::LostMine => CardDefId::LOST_MINE,
            Self::Tomb => CardDefId::TOMB,
            Self::MadMage => CardDefId::MAD_MAGE,
        }
    }
    pub fn rooms(self) -> &'static [DungeonRoom] {
        use DungeonRoom::*;
        match self {
            Self::Undercity => &DungeonRoom::ALL,
            Self::LostMine => &[
                CaveEntrance,
                GoblinLair,
                MineTunnels,
                Storeroom,
                DarkPool,
                FungiCavern,
                Temple,
            ],
            Self::Tomb => &[TrappedEntry, VeilsOfFear, SandfallCell, Oubliette, Cradle],
            Self::MadMage => &[
                YawningPortal,
                DungeonLevel,
                GoblinBazaar,
                TwistedCaverns,
                LostLevel,
                RunestoneCaverns,
                MuiralsGraveyard,
                DeepMines,
                Lair,
            ],
        }
    }
    pub fn entrance(self) -> DungeonRoom {
        self.rooms()[0]
    }
    pub const ORDINARY: [DungeonRoom; 3] = [
        DungeonRoom::CaveEntrance,
        DungeonRoom::TrappedEntry,
        DungeonRoom::YawningPortal,
    ];
    pub const TOKENS: [&'static str; 4] = [
        DungeonRoom::TREASURE,
        "r_1_1_goblin",
        "the_atropal",
        "b_1_1_skeleton",
    ];
}

/// CR 118.12a and 121.6c. Room instructions needing coordinated
/// choices or individual draw records.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum DungeonAction {
    Veils,
    Sandfall,
    OublietteSacrifices,
    DrawThreeAndCast,
}
impl DungeonAction {
    pub fn text(self) -> &'static str {
        match self {
            Self::Veils => "each player loses 2 life unless they discard a card",
            Self::Sandfall => {
                "each player loses 2 life unless they sacrifice a creature, artifact or land"
            }
            Self::OublietteSacrifices => "sacrifice a creature, an artifact and a land",
            Self::DrawThreeAndCast => {
                "draw three cards and reveal them. You may cast one of them without paying its mana cost"
            }
        }
    }
}

impl DungeonRoom {
    pub fn dungeon(self) -> Dungeon {
        use DungeonRoom::*;
        match self {
            CaveEntrance | GoblinLair | MineTunnels | Storeroom | DarkPool | FungiCavern
            | Temple => Dungeon::LostMine,
            TrappedEntry | VeilsOfFear | SandfallCell | Oubliette | Cradle => Dungeon::Tomb,
            YawningPortal | DungeonLevel | GoblinBazaar | TwistedCaverns | LostLevel
            | RunestoneCaverns | MuiralsGraveyard | DeepMines | Lair => Dungeon::MadMage,
            SecretEntrance | Forge | LostWell | Trap | Arena | Stash | Archives | Catacombs
            | Throne => Dungeon::Undercity,
        }
    }
    pub fn final_room(self) -> bool {
        self.exits().is_empty()
    }
}

#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub(super) struct DungeonText(pub Box<[CardDef; 3]>);
impl Default for DungeonText {
    fn default() -> Self {
        Self(Box::new(
            [Dungeon::LostMine, Dungeon::Tomb, Dungeon::MadMage].map(|dungeon| CardDef {
                name: dungeon.name().into(),
                abilities: dungeon
                    .rooms()
                    .iter()
                    .copied()
                    .map(DungeonRoom::instructions)
                    .collect(),
                granted: if dungeon == Dungeon::MadMage {
                    vec![AbilityDef::CombatRule {
                        affected: Affected::Remembered,
                        rule: CombatRule::CantAttack,
                    }]
                } else {
                    Vec::new()
                },
                ..Default::default()
            }),
        ))
    }
}
