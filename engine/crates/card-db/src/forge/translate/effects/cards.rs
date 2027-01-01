//! Read card selection, zone changes and play from exile.

use super::super::{Chain, Rd, Tx, outright_and_quoted};
use super::Link;
use card_model::{
    Amount, CardDest, CardZone, Condition, Effect, ObjRef, Picker, PlayerRef, Selector, Take,
    TargetFilter,
};

impl<'a> Tx<'a> {
    pub(super) fn dig_multiple(
        &mut self,
        rd: &Rd<'a>,
        chain: &mut Chain,
        triggered: bool,
    ) -> Option<Effect> {
        let who = self.player(rd, chain, triggered)?;
        let count = self.amount(rd.get("DigNum")?, chain)?;
        if rd.get("Optional") != Some("True")
            || rd.get("SourceZone").unwrap_or("Library") != "Library"
            || !matches!(who, PlayerRef::You | PlayerRef::Each)
            || !matches!(rd.get("Reveal"), None | Some("True"))
            || !matches!(rd.get("RestRandomOrder"), None | Some("True"))
        {
            self.block("DigMultiple:expected optional library choices");
            return None;
        }
        let reveal = rd.rec.get("Reveal").is_some();
        let rest_random = rd.rec.get("RestRandomOrder").is_some();
        let to = match rd.get("DestinationZone").unwrap_or("Hand") {
            "Hand" => CardDest::Hand,
            "Battlefield" if reveal && who == PlayerRef::You => {
                CardDest::Battlefield { tapped: false }
            }
            _ => {
                self.block("DigMultiple:unsupported destination");
                return None;
            }
        };
        let rest = match (
            rd.get("DestinationZone2").unwrap_or("Library"),
            rd.get("LibraryPosition"),
        ) {
            ("Library", None | Some("-1")) => CardDest::LibraryBottom,
            ("Graveyard", None) if reveal && !rest_random => CardDest::Graveyard,
            _ => {
                self.block("DigMultiple:unsupported remainder");
                return None;
            }
        };
        let mut cards = Vec::new();
        for filter in rd.get("ChangeValid")?.split(',') {
            let kind = match filter {
                "Land" | "Creature" | "Enchantment" => self.selector(filter)?,
                "Spell.!Aura" => self.selector("Instant,Sorcery")?,
                _ if filter.starts_with("Card.") => {
                    let s = self.selector(filter)?;
                    if s.subtypes.len() != 1
                        || s != (Selector {
                            subtypes: s.subtypes.clone(),
                            ..Default::default()
                        })
                    {
                        self.block("DigMultiple:expected a subtype");
                        return None;
                    }
                    s
                }
                _ => {
                    self.block("DigMultiple:unsupported category");
                    return None;
                }
            };
            if cards.contains(&kind) {
                self.block("DigMultiple:duplicate category");
                return None;
            }
            cards.push(kind);
        }
        if cards.len() < 2 || (who == PlayerRef::Each && (reveal || !rest_random)) {
            self.block("DigMultiple:incompatible choices");
            return None;
        }
        if let Some(text) = &self.face.oracle {
            let text = text.to_lowercase();
            if (reveal && text.contains("look at the top") && !text.contains("reveal the top"))
                || (!reveal && text.contains("reveal the top") && !text.contains("look at the top"))
                || (rest_random && text.contains("in any order") && !text.contains("random order"))
                || (!rest_random && text.contains("random order") && !text.contains("in any order"))
            {
                self.block("DigMultiple:look, reveal or order differs from the card");
                return None;
            }
        }
        Some(Effect::Dig {
            attach_equipment: false,
            note_revealed: false,
            entry_counters: None,
            who,
            count,
            reveal,
            take: Take::OnePerKind,
            cards,
            to,
            reveal_taken: !reveal,
            rest,
            rest_random,
        })
    }

    pub(super) fn move_resolving_spell(&mut self, rd: &Rd<'a>) -> Option<Effect> {
        rd.get("Origin");
        rd.get("Defined");
        let shuffle = match rd.get("Shuffle") {
            None => false,
            Some("True") => true,
            Some(_) => {
                self.block("param:ChangeZone.Shuffle");
                return None;
            }
        };
        let to = match rd.get("Destination") {
            Some("Exile") => CardDest::Exile,
            Some("Hand") => CardDest::Hand,
            Some("Library") => self.library_position(rd)?,
            other => {
                self.block(format!("ChangeZone:Stack->{}", other.unwrap_or("?")));
                return None;
            }
        };
        Some(
            if to == CardDest::Exile
                && !shuffle
                && rd.rec.get("SubAbility").is_none()
                && rd.rec.get("WithCountersType") == Some("TIME")
            {
                rd.get("WithCountersType");
                let Some(n) = rd
                    .get("WithCountersAmount")
                    .unwrap_or("1")
                    .parse::<u32>()
                    .ok()
                    .filter(|n| *n > 0)
                else {
                    self.block("ChangeZone:expected a fixed positive time counter count");
                    return None;
                };
                Effect::ThisSpellToExileWithTime(n)
            } else {
                Effect::ThisSpellTo { to, shuffle }
            },
        )
    }

    pub(super) fn choose_from_sideboard_or_exile(
        &mut self,
        rd: &Rd<'a>,
        chain: &mut Chain,
    ) -> Option<Effect> {
        if !matches!(rd.rec.head(), Some(("AB" | "SP", "ChangeZone")))
            || rd.get("Destination") != Some("Hand")
            || rd.get("Hidden") != Some("True")
            || rd.get("Reveal") != Some("True")
            || rd.get("ChangeNum") != Some("1")
            || !chain.targets.is_empty()
            || rd.rec.get("SubAbility").is_some()
        {
            self.block("ChangeZone:expected one optional owned card from exile");
            return None;
        }
        rd.get("Origin");
        rd.get("ChangeTypeDesc");
        let quality = match rd.get("ChangeType") {
            Some("Artifact.YouOwn") => "Artifact",
            Some("Card.Eldrazi+YouOwn") => "Card.Eldrazi",
            _ => {
                self.block("ChangeZone:unsupported wish filter");
                return None;
            }
        };
        Some(Effect::ChooseCards {
            who: PlayerRef::You,
            from: CardZone::Exile,
            cards: vec![self.card_selector(quality)?],
            count: Amount::Fixed(1),
            must: false,
            to: CardDest::Hand,
            reveal: false,
            shuffle: false,
            optional: false,
            share_land_type: false,
            selection: None,
            by: card_model::Picker::Owner,
            shown: card_model::HandShown::No,
            search_also: vec![],
            from_all: false,
            gain_control: false,
        })
    }

    pub(super) fn manifest_effect(
        &mut self,
        rd: &Rd<'a>,
        chain: &mut Chain,
        triggered: bool,
        api: &str,
    ) -> Option<Effect> {
        use card_model::ManifestMode;
        let who = match rd.get("DefinedPlayer") {
            None | Some("You") => PlayerRef::You,
            Some("TargetedController") => {
                self.one_player("TargetedController", chain, triggered, "defined:player ")?
            }
            Some(other) => {
                self.block(format!("{api}:player {other}"));
                return None;
            }
        };
        let cloak = api == "Cloak";
        let (how, amount) = if api == "ManifestDread" {
            let times = match rd.get("Amount") {
                None | Some("1") => 1,
                Some("2") => 2,
                Some(_) => {
                    self.block("ManifestDread:count");
                    return None;
                }
            };
            (ManifestMode::Dread, Amount::Fixed(times))
        } else {
            match (rd.get("Defined"), rd.get("Choices"), rd.get("ChoiceZone")) {
                (Some(defined), None, None)
                    if triggered
                        && defined
                            .strip_prefix("ValidLibrary Card.TopLibrary+ControlledBy ")
                            .is_some_and(|p| {
                                matches!(p, "TriggeredTarget" | "TriggeredPlayer")
                                    && self.trig.is_player(p)
                            })
                        && api == "Manifest"
                        && who == PlayerRef::You
                        && matches!(rd.get("Amount"), None | Some("1")) =>
                {
                    (ManifestMode::TriggeringPlayerLibrary, Amount::Fixed(1))
                }
                (None | Some("TopOfLibrary"), None, None) => (
                    ManifestMode::Library { cloak },
                    self.amount(rd.get("Amount").unwrap_or("1"), chain)?,
                ),
                (None, Some("Card.YouCtrl"), None | Some("Hand")) if who == PlayerRef::You => {
                    (ManifestMode::Hand { cloak }, Amount::Fixed(1))
                }
                _ => {
                    self.block(format!("{api}:unsupported source or choice"));
                    return None;
                }
            }
        };
        Some(Effect::Manifest { who, how, amount })
    }

    pub(super) fn play_exiled_with_source(
        &mut self,
        rd: &Rd<'a>,
        chain: &mut Chain,
        triggered: bool,
        kind: &str,
        root: bool,
    ) -> Option<Effect> {
        let rec = rd.rec;
        if kind != "DB"
            || root
            || !triggered
            || self.in_effect
            || self.in_delayed
            || self.granting != 0
            || !self.permanent()
            || !chain.targets.is_empty()
            || !chain.groups.is_empty()
            || rd.get("Valid") != Some("Card.ExiledWithSource")
            || rd.get("ValidZone") != Some("Exile")
            || rd.get("CopyCard") != Some("True")
            || rd.get("Amount") != Some("All")
            || rd.get("WithoutManaCost") != Some("True")
            || rd.get("ValidSA") != Some("Spell")
            || rd.get("Optional") != Some("True")
            || rec.get("SubAbility").is_some()
            || !self.oracle_says("copy each card exiled with")
            || !matches!(
                chain.effects.as_slice(),
                [Effect::ChooseCards {
                    who: PlayerRef::You,
                    from: CardZone::Graveyard,
                    to: CardDest::Exile,
                    count: Amount::Fixed(1),
                    must: true,
                    by: Picker::Random,
                    ..
                }]
            )
        {
            self.block("Play:unsupported linked copy trigger");
            return None;
        }
        let exile = chain.effects.pop()?;
        chain.effects.push(Effect::Imprint(Box::new(exile)));
        Some(Effect::PlayNow {
            from: card_model::PlaySource::ImprintedCopies,
            cast_only: true,
            spells: Vec::new(),
            free: true,
            optional: true,
            count: None,
        })
    }

    pub(super) fn shuffle_link(
        &mut self,
        rd: &Rd<'a>,
        chain: &mut Chain,
        link: Link<'_>,
    ) -> Option<Effect> {
        let rec = rd.rec;
        let Link {
            kind,
            triggered,
            root,
        } = link;
        // D-294. A separate action at this point in the chain.
        // A preceding search can deliberately leave the order alone.
        let who = if rd.rec.get("ValidTgts").is_some() {
            let i = self.target(rd, chain, false)?;
            if !matches!(
                chain.targets[i as usize],
                TargetFilter::Player | TargetFilter::Opponent
            ) {
                self.block("Shuffle:expected a player");
                return None;
            }
            PlayerRef::Target(i)
        } else if rd.get("Defined") == Some("You")
        // D-1212. An untargeted spell with a printed
        // initial imperative names its own library.
        || (root
            && kind == "SP"
            && self.in_spell
            && !triggered
            && rec.get("Defined").is_none()
            && self.face.oracle.as_deref().is_some_and(|text| {
                // Skip a keyword line with parenthesized
                // reminder text, e.g. demonstrate.
                outright_and_quoted(text).0.split("\\n")
                    .map(str::trim)
                    .find(|line| !line.is_empty() && !self.face.keywords.iter().any(|k| k.eq_ignore_ascii_case(line)))
                    .is_some_and(|line| line.starts_with("shuffle your library.")
                        || line.starts_with("shuffle your library,"))
            }))
        {
            PlayerRef::You
        } else {
            self.block("Shuffle:expected an explicit player");
            return None;
        };
        Some(Effect::Shuffle { who })
    }

    pub(super) fn rearrange_library(
        &mut self,
        rd: &Rd<'a>,
        chain: &mut Chain,
        triggered: bool,
    ) -> Option<Effect> {
        let slot = self.target(rd, chain, false);
        let who = match slot {
            Some(i) => Some(PlayerRef::Target(i)),
            None => self.player(rd, chain, triggered),
        };
        let count = rd.get("NumCards").and_then(|n| self.amount(n, chain));
        let shuffle = rd.get("MayShuffle").is_some();
        let (who, count) = (who?, count?);
        if matches!(who, PlayerRef::Each | PlayerRef::EachOpponent) {
            self.block("RearrangeTopOfLibrary:several libraries");
            return None;
        }
        let dig = Effect::Dig {
            attach_equipment: false,
            note_revealed: false,
            entry_counters: None,
            who,
            count,
            reveal: false,
            take: Take::Exactly(0),
            cards: Vec::new(),
            to: CardDest::LibraryTop,
            reveal_taken: false,
            rest: CardDest::LibraryTop,
            rest_random: false,
        };
        Some(if shuffle {
            Effect::Seq(vec![dig, Effect::May(Box::new(Effect::Shuffle { who }))])
        } else {
            dig
        })
    }

    pub(super) fn reveal_random_hand_card(
        &mut self,
        rd: &Rd<'a>,
        chain: &mut Chain,
        api: &str,
        triggered: bool,
    ) -> Option<Effect> {
        let rec = rd.rec;
        let private = api == "RevealHand";
        if rd.get("Random") != Some("True")
            || rec.get("TargetMin").is_some()
            || rec.get("TargetMax").is_some()
            || (private && rd.get("Look") != Some("True"))
            || !self.oracle_says("at random")
            || (private && !self.oracle_says("look at a card at random"))
            || (!private && !self.oracle_reveals())
        {
            self.block("random hand:unsupported reveal or look");
            return None;
        }
        let who = self.player_subject(rd, chain, triggered)?;
        if !matches!(who, PlayerRef::Target(_))
            && (private || !matches!(who, PlayerRef::You | PlayerRef::TriggeringPlayer))
        {
            self.block("random hand:expected one player");
            return None;
        }
        Some(Effect::RandomHandCard { who, private })
    }

    pub(super) fn inspect_hand(
        &mut self,
        rd: &Rd<'a>,
        chain: &mut Chain,
        api: &str,
        triggered: bool,
    ) -> Option<Effect> {
        let top = api == "PeekAndReveal";
        let private = if top {
            rd.get("NoReveal") == Some("True") && matches!(rd.get("PeekAmount"), None | Some("1"))
        } else {
            rd.get("Look") == Some("True")
        };
        if !private {
            self.block(format!("{api}:expected a private look"));
            return None;
        }
        Some(Effect::LookAt {
            who: self.player_subject(rd, chain, triggered)?,
            top,
        })
    }

    pub(super) fn face_down_library_entry(
        &mut self,
        rd: &Rd<'a>,
        triggered: bool,
    ) -> Option<Effect> {
        if !triggered
            || !self.trig.is_player("TriggeredTarget")
            || rd.get("Defined") != Some("TriggeredTarget")
            || rd.get("GainControl") != Some("True")
            || rd.get("ChangeNum") != Some("All")
            || rd.get("DestinationZone") != Some("Battlefield")
            || rd.get("FaceDown") != Some("True")
        {
            self.block("Dig:unsupported face-down entry");
            return None;
        }
        let Some(count @ 1..) = rd.get("DigNum").and_then(|n| n.parse::<u32>().ok()) else {
            self.block("Dig:unsupported face-down entry count");
            return None;
        };
        Some(Effect::FaceDownLibraryEntry {
            count,
            how: self.face_down_values(rd)?,
        })
    }

    pub(super) fn owner_discovers(
        &mut self,
        rd: &Rd<'a>,
        chain: &mut Chain,
        triggered: bool,
    ) -> Option<Effect> {
        if self.player(rd, chain, triggered)? != PlayerRef::OwnerOf(0)
            || self.svar(rd.get("Num")?)? != "Targeted$CardManaCost"
            || !matches!(
                chain.effects.as_slice(),
                [Effect::PutInto {
                    what: ObjRef::Target(0),
                    to: CardDest::LibraryTop,
                    shuffle: true,
                    below: 0,
                    ..
                }]
            )
        {
            self.block("Discover:expected targeted owner's shuffled permanent");
            return None;
        }
        Some(Effect::TargetOwnerDiscovers)
    }

    pub(super) fn discover_link(&mut self, rd: &Rd<'a>, chain: &mut Chain) -> Option<Effect> {
        if !matches!(rd.get("Defined"), None | Some("You")) {
            self.block("Discover:another player");
            return None;
        }
        let Some(value) = rd.get("Num") else {
            self.block("Discover:missing Num");
            return None;
        };
        Some(Effect::Discover(self.amount(value, chain)?))
    }

    pub(super) fn clash_link(
        &mut self,
        rd: &Rd<'a>,
        chain: &mut Chain,
        triggered: bool,
    ) -> Option<Effect> {
        let with = match rd.get("Defined") {
            None => None,
            Some("TriggeredDefendingPlayer")
                if triggered && self.trig.is_player("TriggeredDefendingPlayer") =>
            {
                Some(PlayerRef::DefendingPlayer)
            }
            _ => {
                self.block("Clash:unsupported participant");
                return None;
            }
        };
        // A target used by a branch is chosen before the
        // clash. It does not determine the opponent (CR 601.2c).
        if rd.rec.get("ValidTgts").is_some() {
            if with.is_some()
                || !chain.targets.is_empty()
                || !rd.get("WinSubAbility").is_some_and(|name| {
                    self.records
                        .iter()
                        .any(|(n, record)| n == name && record.get("Defined") == Some("Targeted"))
                })
            {
                self.block("Clash:unsupported target");
                return None;
            }
            self.target(rd, chain, false)?;
        }
        let mut branch = |key| match rd.get(key) {
            Some(name) => self.branch(name, chain, triggered, "Clash").map(Box::new),
            None => Some(Box::new(Effect::Seq(Vec::new()))),
        };
        Some(Effect::Clash {
            with,
            won: branch("WinSubAbility")?,
            otherwise: branch("OtherwiseSubAbility")?,
        })
    }

    pub(super) fn scry_or_surveil(
        &mut self,
        rd: &Rd<'a>,
        chain: &mut Chain,
        api: &str,
        triggered: bool,
    ) -> Option<Effect> {
        let who = match self.target(rd, chain, false) {
            Some(i) if chain.targets[i as usize].allows_players() => Some(PlayerRef::Target(i)),
            Some(_) => {
                self.block(format!("{api}:target"));
                return None;
            }
            None => self.player(rd, chain, triggered),
        };
        let key = if api == "Scry" { "ScryNum" } else { "Amount" };
        let amount = self.amount(rd.get(key).unwrap_or("1"), chain);
        Some(match api {
            "Scry" => Effect::Scry {
                who: who?,
                amount: amount?,
            },
            _ => Effect::Surveil {
                who: who?,
                amount: amount?,
            },
        })
    }

    pub(super) fn connive_link(
        &mut self,
        rd: &Rd<'a>,
        chain: &mut Chain,
        triggered: bool,
        condition: &Option<Condition>,
        turn: &Option<Condition>,
        unless: (Option<&str>, Option<&str>, bool),
    ) -> Option<Effect> {
        let rec = rd.rec;
        let count = self.amount(rd.get("ConniveNum").unwrap_or("1"), chain)?;
        let what = self.permanent_ref(rd, chain, triggered)?;
        match what {
            ObjRef::This | ObjRef::Target(_) => {}
            ObjRef::Triggering if self.trig.entered => {}
            ObjRef::Triggering
                if self.trig.combat_source
                    && rec.get("Defined") == Some("TriggeredSourceLKICopy") => {}
            _ => {
                self.block("Connive:unknown permanent");
                return None;
            }
        }
        // CR 603.12. Only chain an unconditional reflexive
        // trigger if this action is guaranteed to occur.
        if rec.get("SubAbility").is_some_and(|name| {
            self.records
                .iter()
                .any(|(n, r)| n == name && r.head() == Some(("DB", "ImmediateTrigger")))
        }) && !(what == ObjRef::This
            && matches!(count, Amount::Fixed(n) if n > 0)
            && condition.is_none()
            && turn.is_none()
            && unless.0.is_none())
        {
            self.block("Connive:conditional reflexive trigger");
            return None;
        }
        Some(Effect::Connive { what, count })
    }

    pub(super) fn explore_link(
        &mut self,
        rd: &Rd<'a>,
        chain: &mut Chain,
        triggered: bool,
    ) -> Option<Effect> {
        let rec = rd.rec;
        let count = self.amount(rd.get("Num").unwrap_or("1"), chain)?;
        Some(
            if let Some(filter) = rec.get("Defined").and_then(|d| d.strip_prefix("Valid ")) {
                if count != Amount::Fixed(1) || rec.get("ValidTgts").is_some() {
                    self.block("Explore:ambiguous group");
                    return None;
                }
                rd.get("Defined");
                Effect::ExploreAll(self.selector(filter)?)
            } else {
                let what = match rec.get("Defined") {
                    Some("Remembered")
                        if rec.get("ValidTgts").is_none()
                            && chain.noted_at == Some("Battlefield")
                            && matches!(chain.effects.last(), Some(Effect::Note(inner))
                        if matches!(**inner,
                            Effect::ReturnToBattlefield { what: ObjRef::Target(_) } |
                            Effect::PutInto { what: ObjRef::Target(_), to: CardDest::Battlefield { .. }, .. })) =>
                    {
                        self.object(rd, chain, triggered)?
                    }
                    _ => self.permanent_ref(rd, chain, triggered)?,
                };
                match what {
                    ObjRef::This | ObjRef::Target(_) | ObjRef::Noted => {}
                    ObjRef::Triggering if self.trig.entered => {}
                    _ => {
                        self.block("Explore:unknown explorer");
                        return None;
                    }
                }
                Effect::Explore { what, count }
            },
        )
    }
}
