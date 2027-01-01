//! Mana abilities and triggers. Preserve restrictions, source properties
//! and side effects independently of the mana produced.

use super::{
    Alt, Rd, Record, TrigCtx, Tx, card_type, cost_tokens, mana_letter, monarch_check,
    positive_keyword_number, require_fields, shape,
};
use card_model::{
    AbilityDef, Affected, Amount, CardType, Cmp, Color, Condition, Cost, CounterKind, Effect,
    ManaCost, ManaExtra, ManaProduce, ManaRestriction, ManaTo, ManaType, ObjRef, PlayerRef,
    ReplaceWith, Replaces, Selector, Trigger, Who,
};

impl<'a> Tx<'a> {
    /// `RestrictValid$` of a mana ability: `Spell.<card filter>` and
    /// `Activated.<permanent filter>+inZoneBattlefield`, separated by commas.
    pub(super) fn mana_restriction(&mut self, text: &str) -> Option<ManaRestriction> {
        let mut out = ManaRestriction::default();
        // CR 106.6. The exclusion applies to casting only. Mixing it
        // with a list of positive restrictions isn't the same thing.
        if text == "CantPayGenericCosts" {
            out.cant_pay_generic = true;
            return Some(out);
        }
        if let Some(origin) = Self::origin_filter(text, "Spell.") {
            out.cast_origin = Some(origin);
            return Some(out);
        }
        if text == "CostContainsX" {
            out.cost_contains_x = true;
            return Some(out);
        }
        if text == "CantCastNonArtifactSpells" {
            out.cant_cast_nonartifact = true;
            return Some(out);
        }
        for part in text.split(',').map(str::trim) {
            if part == "Spell.withDevoid" {
                out.devoid = true;
                continue;
            }
            if part == "Spell.withFreerunning" {
                out.freerunning = true;
                continue;
            }
            if part == "Activated.Equip" {
                out.equip = true;
                continue;
            }
            if part == "Static.isTurnFaceUp" {
                out.turn_face_up = true;
                continue;
            }
            if part == "Activated.ClassLevelUp" {
                out.class_level_up = true;
                continue;
            }
            let (kind, props) = part.split_once('.').unwrap_or((part, ""));
            let mut props: Vec<&str> = props.split('+').filter(|p| !p.is_empty()).collect();
            let on_battlefield = props.contains(&"inZoneBattlefield");
            props.retain(|p| *p != "inZoneBattlefield");
            // The filter is about the spell's card / the ability's source. A card type
            // first is the head of our filters ("Creature+Dragon" = "Creature.Dragon").
            let filter = match props.split_first() {
                None => "Card".to_string(),
                Some((first, rest)) if card_type(first).is_some() => {
                    format!("{first}.{}", rest.join("+"))
                }
                Some(_) => format!("Card.{}", props.join("+")),
            };
            match (kind, on_battlefield) {
                ("Spell", false) => out.spells.push(self.selector(&filter)?),
                ("Activated", true) => out.abilities.push(self.selector(&filter)?),
                // Without `inZoneBattlefield`: an ability of such a source anywhere (a
                // card's cycling from the hand too).
                ("Activated", false) => out.sources.push(self.selector(&filter)?),
                _ => {
                    self.block(format!("Mana:RestrictValid {kind}"));
                    return None;
                }
            }
        }
        Some(out)
    }

    /// `T:Mode$ TapsForMana | … | Static$ True | Execute$ X` with `X` a `DB$ Mana` or a
    /// `DB$ ManaReflected | ReflectProperty$ Produced`: "whenever [a permanent] is tapped for
    /// mana, [someone] adds an additional …" — a triggered mana ability (CR 605.1b, 106.12a;
    /// D-102). Forge's `Static$ True` is what makes it resolve at once (605.4a); without it,
    /// or adding no mana, it is an ordinary triggered ability (605.5a), not built here.
    pub(super) fn mana_trigger(&mut self, rec: &'a Record) -> Option<(&'a str, AbilityDef)> {
        let rd = Rd::new(rec, "trig TapsForMana");
        if rd.get("Static") != Some("True") {
            self.block("trig:TapsForMana not a mana ability");
            return None;
        }
        // "Whenever enchanted land is tapped for mana": an Aura's host.
        let tapped = match rd.get("ValidCard") {
            Some("Card.AttachedBy" | "Land.AttachedBy") if self.enchant.is_some() => {
                Some(Affected::Enchanted)
            }
            Some(v) if !v.contains("AttachedBy") => self.selector(v).map(Affected::All),
            other => {
                self.block(format!(
                    "trig:TapsForMana card {}",
                    other.map(shape).unwrap_or_else(|| "?".into())
                ));
                None
            }
        };
        let by = match rd.get("Activator") {
            None => Some(Who::Any),
            Some("You") => Some(Who::You),
            Some(other) => {
                self.block(format!("trig:TapsForMana activator {other}"));
                None
            }
        };
        match rd.get("TriggerZones") {
            None | Some("Battlefield") => {}
            Some(z) => self.block(format!("trig:TapsForMana zone {z}")),
        }
        let monarch = monarch_check(&rd);
        let produced = rd.get("Produced");
        let exec = rd.get("Execute").unwrap_or("");
        rd.get("TriggerDescription");
        rd.finish(&mut self.blockers);
        let body = self.sub(exec)?;
        let adds_to = self.mana_trigger_body(body);
        let (tapped, by, (adds, to)) = (tapped?, by?, adds_to?);
        let adds = match (produced, adds) {
            (None, adds) => adds,
            (Some("ChosenColor"), ManaExtra::Chosen) => ManaExtra::MatchingChosen,
            (Some(raw), ManaExtra::Types(v))
                if v.len() == 1 && v[0].symbol().trim_matches(['{', '}']) == raw =>
            {
                ManaExtra::Matching(v[0])
            }
            _ => {
                self.block("trig:TapsForMana.Produced must match a single additional mana");
                return None;
            }
        };
        Some((
            exec,
            AbilityDef::ManaTrigger {
                monarch,
                tapped,
                by,
                adds,
                to,
            },
        ))
    }

    /// CR 605.1b. Forge splits a single mana-added trigger
    /// by whether the original ability uses the stack. The
    /// resulting trigger watches mana added, in either case.
    pub(super) fn land_mana_bonus(&mut self) -> Option<(&'a str, AbilityDef)> {
        let mut lines = self
            .face
            .triggers
            .iter()
            .filter(|rec| rec.get("Mode") == Some("ManaAdded"));
        let first = lines.next()?;
        let second = lines.next()?;
        if lines.next().is_some() || self.in_effect || self.granting != 0 || !self.permanent() {
            return None;
        }
        let exec = first.get("Execute")?;
        for (rec, mana) in [(first, true), (second, false)] {
            let rd = Rd::new(rec, "trig ManaAdded");
            if rd.get("ValidSource") != Some("Land")
                || rd.get("Produced") != Some("ChosenColor")
                || rd.get("Player") != Some("You")
                || rd.get("Execute") != Some(exec)
                || rd.get("TriggerZones") != Some("Battlefield")
                || rd.get("ValidSA")
                    != Some(if mana {
                        "SpellAbility.ManaAbility"
                    } else {
                        "SpellAbility.!ManaAbility"
                    })
                || rd.get("Static") != mana.then_some("True")
                || rd.get("Secondary") != (!mana).then_some("True")
            {
                return None;
            }
            rd.get("TriggerDescription");
            rd.finish(&mut self.blockers);
        }
        let body = self.sub(exec)?;
        if body.head() != Some(("DB", "Mana"))
            || !matches!(
                self.mana_trigger_body(body),
                Some((ManaExtra::Chosen, ManaTo::You))
            )
        {
            return None;
        }
        Some((exec, AbilityDef::LandManaBonus))
    }

    /// What a triggered mana ability adds, and to whom (D-102).
    pub(super) fn mana_trigger_body(&mut self, body: &'a Record) -> Option<(ManaExtra, ManaTo)> {
        let api = body.head().map(|(_, a)| a).unwrap_or("?");
        let rd = Rd::new(body, api);
        let to = match rd.get("Defined") {
            None | Some("You") => Some(ManaTo::You),
            Some("TriggeredCardController") => Some(ManaTo::TappedController),
            Some("TriggeredActivator") => Some(ManaTo::Activator),
            Some(other) => {
                self.block(format!("trig:TapsForMana mana to {}", shape(other)));
                None
            }
        };
        let letter = |w: &str| match w {
            "W" => Some(ManaType::White),
            "U" => Some(ManaType::Blue),
            "B" => Some(ManaType::Black),
            "R" => Some(ManaType::Red),
            "G" => Some(ManaType::Green),
            "C" => Some(ManaType::Colorless),
            _ => None,
        };
        let adds = match api {
            // CR 106.12a: "one mana of any type that land produced".
            "ManaReflected" => {
                let ok = rd.get("ColorOrType") == Some("Type")
                    && rd.get("ReflectProperty") == Some("Produced");
                if ok {
                    Some(ManaExtra::SameType)
                } else {
                    self.block("trig:TapsForMana reflected");
                    None
                }
            }
            "Mana" => {
                let n = match rd.get("Amount") {
                    None => Some(1),
                    Some(t) => t.parse::<u32>().ok().filter(|n| *n > 0),
                };
                let words: Vec<&str> = rd
                    .get("Produced")
                    .unwrap_or("")
                    .split_whitespace()
                    .collect();
                match (n, words.as_slice()) {
                    (None, [unit])
                        if let Some(mana) = letter(unit)
                            && let Some(value) =
                                rd.get("Amount").and_then(|name| self.svar(name))
                            && let Some(kind) = value
                                .strip_prefix("Count$Valid ")
                                .and_then(card_model::CreatureType::named) =>
                    {
                        Some(ManaExtra::PerSubtype { mana, kind })
                    }
                    (None, _) => {
                        self.block("trig:TapsForMana counted");
                        None
                    }
                    (Some(1), ["Any"]) => Some(ManaExtra::AnyColor),
                    (Some(1), ["Chosen"]) => Some(ManaExtra::Chosen),
                    (Some(n), ["Combo", "Any"]) => Some(ManaExtra::Combination(n)),
                    (Some(n), w) if !w.is_empty() && w.iter().all(|x| letter(x).is_some()) => {
                        let one: Vec<ManaType> = w.iter().filter_map(|x| letter(x)).collect();
                        Some(ManaExtra::Types(
                            (0..n).flat_map(|_| one.iter().copied()).collect(),
                        ))
                    }
                    _ => {
                        self.block(format!(
                            "trig:TapsForMana adds {}",
                            words.first().copied().unwrap_or("?")
                        ));
                        None
                    }
                }
            }
            other => {
                self.block(format!("trig:TapsForMana does {other}"));
                None
            }
        };
        rd.finish(&mut self.blockers);
        Some((adds?, to?))
    }

    // CR 106.7, 605.3b. ManaReflectedEffect repeats the chosen
    // type for every unit. A count of Card.Self is zero or one.
    // GE1 on the count therefore asks for the card's own threshold.
    fn reflected_amount(&mut self, text: &str) -> Option<Amount> {
        if let Ok(n @ 1..) = text.parse::<u32>() {
            return Some(Amount::Fixed(n));
        }
        let (var, values) = self
            .svar(text)?
            .strip_prefix("Count$Compare ")?
            .split_once(" GE1.")?;
        let (yes, no) = values.split_once('.')?;
        let (minimum, kind) = self
            .svar(var)?
            .strip_prefix("Count$Valid Card.Self+counters_GE")?
            .split_once('_')?;
        if kind.contains([',', '+', '.', '/']) {
            return None;
        }
        Some(Amount::IfAtLeast {
            test: Box::new(Amount::CountersOnThis(self.counter_kind(Some(kind))?)),
            at_least: minimum.parse().ok()?,
            then: yes.parse().ok()?,
            otherwise: no.parse().ok()?,
        })
    }

    /// D-165. Forge's Player.hasUrzaLands tests for the three subtype
    /// pairs. Each printed ability names just the two complementary
    /// pairs. Derive them once, before the source can change types.
    fn mana_expression(&mut self, name: &str) -> Option<Amount> {
        let Some(values) = self
            .svar(name)
            .and_then(|s| s.strip_prefix("Count$UrzaLands."))
        else {
            return self.expr(name);
        };
        let has = |ty: &str| self.face.types.iter().any(|t| t == ty);
        let other: Vec<_> = ["Mine", "Power-Plant", "Tower"]
            .into_iter()
            .filter(|t| !has(t))
            .map(|t| vec!["Urza's".into(), t.into()])
            .collect();
        if has("Land")
            && (has("Urza's") || has("Urza’s"))
            && other.len() == 2
            && let Some((yes, no)) = values.split_once('.')
            && let (Ok(then), Ok(otherwise)) = (yes.parse(), no.parse())
        {
            return Some(Amount::IfAtLeast {
                test: Box::new(Amount::ControlsLands(other)),
                at_least: 1,
                then,
                otherwise,
            });
        }
        self.block("Mana:invalid UrzaLands expression or source");
        None
    }

    /// `AB$ Mana` / `AB$ ManaReflected`: a mana ability (CR 605.1a; D-049, D-052, D-066).
    // CR 605.1a. ChooseColor followed by Mana is one mana
    // ability. Clearing the choice makes it local to this resolution.
    pub(super) fn devotion_mana(&mut self, rec: &'a Record) -> Option<AbilityDef> {
        let rd = Rd::new(rec, "ChooseColor");
        let cost = self.cost(rd.get("Cost")?)?;
        if !crate::validation::costs::devotion_cost(&cost) {
            self.block("Mana:devotion cost");
            return None;
        }
        let pay = self.sub(rd.get("SubAbility")?)?;
        rd.finish(&mut self.blockers);
        let mana = Rd::new(pay, "Mana");
        let amount = mana.get("Amount").and_then(|name| self.svar(name));
        if pay.head() != Some(("DB", "Mana"))
            || mana.get("Produced") != Some("Chosen")
            || amount != Some("Count$Devotion.Chosen")
        {
            self.block("Mana:devotion expression");
            return None;
        }
        let Some(end) = mana.get("SubAbility").and_then(|name| self.sub(name)) else {
            self.block("Mana:devotion missing cleanup");
            return None;
        };
        mana.finish(&mut self.blockers);
        let cleanup = Rd::new(end, "Cleanup");
        if end.head() != Some(("DB", "Cleanup")) || cleanup.get("ClearChosenColor") != Some("True")
        {
            self.block("Mana:devotion cleanup");
            return None;
        }
        cleanup.finish(&mut self.blockers);
        Some(AbilityDef::Mana {
            instant_speed: false,
            once_each_turn: false,
            cost,
            produce: ManaProduce::Devotion,
            only_if: None,
            spend: None,
            then: None,
            riders: Default::default(),
        })
    }

    // Two mutually exclusive instructions in one tap ability.
    // Check the same count in both branches.
    fn conditional_mana(&mut self, rec: &'a Record) -> Option<AbilityDef> {
        let rd = Rd::new(rec, "Mana");
        let before = rd.get("Produced")?;
        if rd.get("Cost") != Some("T") || rd.get("ConditionSVarCompare") != Some("EQ0") {
            return None;
        }
        let name = rd.get("ConditionCheckSVar")?;
        let count = self.svar(name)?;
        let sub = self.sub(rd.get("SubAbility")?)?;
        rd.finish(&mut self.blockers);
        let other = Rd::new(sub, "Mana");
        let after = other.get("Produced")?;
        if sub.head() != Some(("DB", "Mana"))
            || other.get("ConditionCheckSVar") != Some(name)
            || other.get("ConditionSVarCompare") != Some("GE1")
        {
            return None;
        }
        other.finish(&mut self.blockers);
        Some(AbilityDef::Mana {
            instant_speed: false,
            once_each_turn: false,
            cost: Cost {
                tap: true,
                ..Default::default()
            },
            produce: if count == "PlayerCountPropertyYou$LandsPlayed" {
                ManaProduce::LandPlayed {
                    before: mana_letter(before)?,
                    after: mana_letter(after)?,
                }
            } else {
                if before != "C" || after != "Any" {
                    return None;
                }
                let kind = count.strip_prefix("Count$CardCounters.")?;
                ManaProduce::AnyColorIfCounter(self.counter_kind(Some(kind))?)
            },
            only_if: None,
            spend: None,
            then: None,
            riders: Default::default(),
        })
    }

    // D-1140. The activation and the output are linked. Require
    // one of each on this face and a matching zero-counter guard.
    pub(super) fn noted_mana(&mut self, charging: bool) -> Option<AbilityDef> {
        if self.granting != 0 || self.in_effect || !self.permanent() {
            return None;
        }
        let mut charges = self
            .face
            .abilities
            .iter()
            .filter(|a| a.get("RememberCostMana").is_some());
        let mut draws = self
            .face
            .abilities
            .iter()
            .filter(|a| a.get("Produced") == Some("Special LastNotedType"));
        let charge = charges.next()?;
        let draw = draws.next()?;
        if charges.next().is_some() || draws.next().is_some() {
            return None;
        }
        let guard = charge.get("CheckSVar")?;
        let counter = charge.get("CounterType")?;
        require_fields(
            charge,
            &[
                ("AB", "PutCounter"),
                ("Cost", "1 T"),
                ("RememberCostMana", "True"),
                ("CounterType", counter),
                ("CounterNum", "1"),
                ("CheckSVar", guard),
                ("SVarCompare", "EQ0"),
            ],
        )?;
        if self.svar(guard)? != format!("Count$CardCounters.{counter}") {
            return None;
        }
        let cost = format!("T SubCounter<1/{counter}>");
        require_fields(
            draw,
            &[
                ("AB", "Mana"),
                ("Cost", &cost),
                ("Produced", "Special LastNotedType"),
            ],
        )?;
        let kind = self.counter_kind(Some(counter))?;
        if !matches!(kind, CounterKind::Named(_)) || kind.keyword().is_some() {
            return None;
        }
        let [charge, draw] = card_model::mana_storage(kind);
        Some(if charging { charge } else { draw })
    }

    pub(super) fn mana_ability(&mut self, rec: &'a Record, api: &str) -> Option<AbilityDef> {
        if api == "Mana"
            && rec.get("ConditionCheckSVar").is_some()
            && rec.get("ConditionSVarCompare") == Some("EQ0")
            && rec.get("SubAbility").is_some()
        {
            let a = self.conditional_mana(rec);
            if a.is_none() {
                self.block("Mana:conditional pair");
            }
            return a;
        }
        let rd = Rd::new(rec, api);
        // D-820. This flag hides the separate activated text
        // already displayed by the max speed ability.
        if self.granting > 0
            && rec.get("Secondary") == Some("True")
            && rec
                .get("PrecostDesc")
                .is_some_and(|s| s.starts_with("Max speed"))
        {
            rd.get("Secondary");
        }
        let once_each_turn = match rd.get("ActivationLimit") {
            None => false,
            Some("1") if api == "Mana" && self.granting == 0 && !self.in_effect => true,
            Some(_) => {
                self.block("Mana:per-turn activation limit");
                return None;
            }
        };
        let instant_speed = match rd.get("InstantSpeed") {
            None => false,
            Some("True") => true,
            Some(_) => {
                self.block("Mana:InstantSpeed");
                return None;
            }
        };
        let cost = rd.get("Cost").and_then(|c| {
            // CR 701.43. This is a mandatory payment of the mana
            // ability. The optional attack cost has its own parser.
            let mut tokens = cost_tokens(c);
            // D-2106. The same untap symbol and fixed mana
            // price as on an ordinary activated ability.
            if tokens.contains(&"Q") {
                return self.activation_cost(c);
            }
            if c == "T Forage" {
                return Some(Cost {
                    tap: true,
                    forage: true,
                    ..Default::default()
                });
            }
            // D-1304. This X belongs to the activation, not an outer spell.
            if let Some(parts) = c.strip_suffix(" tapXType<X/Card.token/token>") {
                let mut cost = self.cost(parts)?;
                if self.svar("X")? != "Count$xPaid" {
                    self.block("Mana:token price needs an announced X");
                    return None;
                }
                cost.choice_x = Some(Box::new(card_model::ActivationChoice::Tap(vec![
                    Selector {
                        token: Some(true),
                        ..Default::default()
                    },
                ])));
                return Some(cost);
            }
            if let Some(index) = tokens.iter().position(|t| *t == "Discard<0/Hand>") {
                tokens.remove(index);
                let mut cost = self.cost(&tokens.join(" "))?;
                cost.discard_hand = true;
                return Some(cost);
            }
            let Some(index) = tokens.iter().position(|t| t.starts_with("Exert<")) else {
                return self.cost(c);
            };
            let exert = tokens.remove(index);
            let args = exert
                .strip_prefix("Exert<")
                .and_then(|s| s.strip_suffix('>'))
                .unwrap_or("")
                .split('/')
                .collect::<Vec<_>>();
            if !matches!(args.as_slice(), ["1", "CARDNAME"] | ["1", "CARDNAME", _])
                || tokens.iter().filter(|t| **t == "T").count() != 1
            {
                self.block("Mana:cost exert");
                return None;
            }
            let mut cost = self.cost(&tokens.join(" "))?;
            cost.exert_self = true;
            if !crate::validation::costs::tap_exert_cost(&cost) {
                self.block("Mana:cost exert");
                return None;
            }
            Some(cost)
        });
        let letter = |w: &&str| mana_letter(w);
        let colors =
            || -> Vec<ManaType> { Color::ALL.into_iter().map(ManaType::from_color).collect() };
        let produce = if api == "Mana"
            && self.face.abilities.iter().any(Self::return_link)
            && let Some((test, quantities)) = rd
                .rec
                .get("Amount")
                .and_then(|key| self.svar(key))
                .and_then(|s| s.strip_prefix("Count$Compare "))
                .and_then(|s| s.split_once(" GE1."))
            && self.svar(test) == Some("Count$ValidExile Card.ExiledWithSource")
        {
            let (high, low) = quantities.split_once('.')?;
            let amount = |s: &str| s.parse::<u8>().ok().filter(|&n| n > 0);
            rd.get("Amount");
            Some(ManaProduce::IfLinked {
                mana: mana_letter(rd.get("Produced")?)?,
                with: amount(high)?,
                without: amount(low)?,
            })
        } else if api == "Mana"
            && rd.rec.get("Produced") == Some("Any")
            && rd.rec.get("Amount") == Some("X")
            && self.svar("X") == Some("Exiled$CardManaCost/Plus.1")
        {
            rd.get("Produced");
            rd.get("Amount");
            Some(ManaProduce::ExiledCreaturePlusOne)
        } else if api == "ManaReflected" && rd.get("Valid") == Some("Defined.Sacrificed") {
            if rd.get("ReflectProperty") != Some("Produce")
                || rd.get("ColorOrType") != Some("Type")
                || rd.get("Amount").is_some_and(|n| n != "1")
            {
                self.block("ManaReflected:expected one type from a sacrificed land");
                return None;
            }
            Some(ManaProduce::SacrificedLand)
        } else if api == "ManaReflected"
            && matches!(
                rd.get("Valid"),
                Some("Defined.Imprinted" | "Defined.ExiledWith")
            )
        {
            if rd.get("ReflectProperty") != Some("Is")
                || rd.get("ColorOrType") != Some("Color")
                || rd.get("Amount").is_some_and(|n| n != "1")
            {
                self.block("ManaReflected:imprinted colors");
                return None;
            }
            Some(if rd.rec.get("Valid") == Some("Defined.ExiledWith") {
                ManaProduce::ExiledColors
            } else {
                ManaProduce::ImprintedColor
            })
        } else if api == "ManaReflected"
            && let Some(text) = rd.rec.get("Valid")
            && (text == "Defined.Self" || text.starts_with("Defined.ValidGraveyard "))
        {
            rd.get("Valid");
            if rd.get("ReflectProperty") != Some("Is")
                || rd.get("ColorOrType") != Some("Color")
                || rd.get("Amount").is_some_and(|s| s != "1")
            {
                self.block("ManaReflected:color of a source or graveyard card");
                return None;
            }
            if let Some(valid) = text.strip_prefix("Defined.ValidGraveyard ") {
                let mut from = self.selector(valid)?;
                if valid.split(['.', '+']).any(|s| s == "Permanent")
                    || from
                        != (Selector {
                            owner: Who::You,
                            types: from.types.clone(),
                            supertypes: from.supertypes.clone(),
                            subtypes: from.subtypes.clone(),
                            ..Default::default()
                        })
                {
                    self.block("ManaReflected:expected cards of a kind in your graveyard");
                    return None;
                }
                from.owner = Who::Any;
                Some(ManaProduce::GraveyardColor { from })
            } else {
                Some(ManaProduce::SourceColor)
            }
        } else if api == "ManaReflected" {
            // "Add one mana of any color/type that a [Valid] could produce" (CR 106.7).
            let types = match rd.get("ColorOrType") {
                Some("Color") => Some(false),
                Some("Type") => Some(true),
                other => {
                    self.block(format!(
                        "ManaReflected:ColorOrType {}",
                        other.unwrap_or("?")
                    ));
                    None
                }
            };
            let property = rd.get("ReflectProperty");
            if !matches!(property, Some("Produce" | "Is")) {
                self.block(format!("ManaReflected:{}", property.unwrap_or("?")));
            }
            let from = match rd.get("Valid") {
                // CR 205.4c. A basic land still needs the land card type.
                Some("Basic.YouCtrl") if property == Some("Produce") && types == Some(false) => {
                    self.selector("Land.Basic+YouCtrl")
                }
                Some(v) if !v.starts_with("Defined.") => self.selector(v),
                other => {
                    self.block(format!("ManaReflected:Valid {}", other.unwrap_or("?")));
                    None
                }
            };
            if let Some(text) = rd.get("Amount").filter(|a| *a != "1") {
                if let (Some(types), Some(from), Some("Produce"), Some(amount)) =
                    (types, from, property, self.reflected_amount(text))
                {
                    Some(ManaProduce::ReflectedCounted {
                        from,
                        types,
                        amount: Box::new(amount),
                    })
                } else {
                    self.block("ManaReflected:Amount");
                    return None;
                }
            } else {
                match (types, from, property) {
                    (Some(types), Some(from), Some("Produce")) => {
                        Some(ManaProduce::Reflected { from, types })
                    }
                    // "Add one mana of any color among [those permanents]" (D-102).
                    (Some(false), Some(from), Some("Is")) => Some(ManaProduce::ColorAmong { from }),
                    (Some(true), _, Some("Is")) => {
                        self.block("ManaReflected:Is type");
                        return None;
                    }
                    _ => return None,
                }
            }
        } else if api == "Mana"
            && let Some(each) = rd.get("Each")
        {
            // D-1807. Forge ManaEffect chooses one color per iteration
            // of Amount and produces Each mana of that color. A single
            // iteration must stay together even in a payment plan.
            if !matches!(rd.get("Amount"), None | Some("1")) {
                self.block("Mana:multiple color choices with Each");
                return None;
            }
            let words: Vec<_> = rd
                .get("Produced")
                .unwrap_or_default()
                .split_whitespace()
                .collect();
            let of = match words.as_slice() {
                ["Combo", "Any"] => colors(),
                ["Combo", options @ ..] if options.len() >= 2 => {
                    let mut types = Vec::new();
                    for item in options {
                        let Some(t) = mana_letter(item) else {
                            self.block("Mana:Each needs ordinary colors");
                            return None;
                        };
                        if t == ManaType::Colorless || types.contains(&t) {
                            self.block("Mana:Each needs distinct colors");
                            return None;
                        }
                        types.push(t);
                    }
                    types
                }
                _ => {
                    self.block("Mana:Each needs Combo");
                    return None;
                }
            };
            let amount = match each.parse::<u32>() {
                Ok(0) => {
                    self.block("Mana:zero Each");
                    return None;
                }
                Ok(n) => Amount::Fixed(n),
                Err(_) => self.mana_expression(each)?,
            };
            if !crate::mana_countable(&amount, cost.as_ref()?) {
                self.block("Mana:unsupported Each amount");
                return None;
            }
            Some(ManaProduce::Counted { of, amount })
        } else {
            // `Amount$`: how many times the whole of `Produced$` is made — a number, or a
            // variable counted as the ability resolves.
            let (times, counted) = match rd.get("Amount") {
                None => (Some(1), None),
                // CR 107.3a. The cost parser verifies Count$xPaid.
                Some("X")
                    if cost
                        .as_ref()
                        .is_some_and(|c| c.remove_x_counters.is_some() || c.choice_x.is_some()) =>
                {
                    (None, Some(Amount::X))
                }
                Some(n) => match n.parse::<u32>() {
                    Ok(n) => (Some(n).filter(|n| *n > 0), None),
                    Err(_) => match self.mana_expression(n) {
                        // "For each [permanent you control]" (D-066), "for each charge
                        // counter on this", "for each … card in your graveyard", devotion
                        // (D-102): counted as it resolves (CR 605.3b), what paying can't
                        // change (`card_db::mana_countable`).
                        Some(
                            a @ Amount::PaidSacrifice(card_model::SacrificeMeasure::ManaValue),
                        ) => (None, Some(a)),
                        Some(a) if crate::mana_countable(&a, &card_model::Cost::default()) => {
                            (None, Some(a))
                        }
                        Some(Amount::Count(_)) => {
                            self.block("Mana:counted tapped permanents");
                            return None;
                        }
                        Some(Amount::LifeTotal) => {
                            self.block("Mana:counted life");
                            return None;
                        }
                        Some(other) => {
                            // Named by what it counts (D-102).
                            let kind = format!("{other:?}");
                            let kind = kind.split(['(', ' ', '{']).next().unwrap_or("?");
                            self.block(format!("Mana:counted {kind}"));
                            return None;
                        }
                        None => return None,
                    },
                },
            };
            let words: Vec<&str> = rd
                .get("Produced")
                .unwrap_or("")
                .split_whitespace()
                .collect();
            match (times, counted) {
                (_, Some(amount)) => match words.as_slice() {
                    // "Add X mana of any one color", "Add {B} for each Swamp you control".
                    ["Any"] => Some(ManaProduce::Counted {
                        of: colors(),
                        amount,
                    }),
                    [one] => letter(one).map(|t| ManaProduce::Counted {
                        of: vec![t],
                        amount,
                    }),
                    // "Add X mana in any combination of colors / of {U} and/or {R}" (D-102).
                    ["Combo", "Any"] => Some(ManaProduce::CombinationCounted {
                        of: colors(),
                        amount,
                    }),
                    ["Combo", of @ ..] if of.len() >= 2 => of
                        .iter()
                        .map(letter)
                        .collect::<Option<Vec<ManaType>>>()
                        .map(|mut of| {
                            of.dedup();
                            ManaProduce::CombinationCounted { of, amount }
                        }),
                    _ => None,
                },
                (Some(n), None) => match words.as_slice() {
                    // "Add one mana of the chosen color" (`n` of it), "Add {B} or one mana of
                    // the chosen color" (CR 607.2d; D-102).
                    ["Chosen"] => Some(ManaProduce::Chosen {
                        also: Vec::new(),
                        count: n,
                    }),
                    ["Combo", of @ .., "Chosen"] if n == 1 && !of.is_empty() => of
                        .iter()
                        .map(letter)
                        .collect::<Option<Vec<ManaType>>>()
                        .map(|also| ManaProduce::Chosen { also, count: 1 }),
                    // One colour of the player's choice, `n` mana of it.
                    ["Any"] if n == 1 => Some(ManaProduce::AnyColor),
                    ["Any"] => Some(ManaProduce::Times {
                        of: colors(),
                        count: n,
                    }),
                    // "Add {W} or {U}"; with `Amount$ n`, `n` mana each of any listed
                    // colour ("in any combination").
                    ["Combo", "AnyDifferent"] if n == 2 => Some(ManaProduce::DifferentPair),
                    ["Combo", "Any"] if n == 1 => Some(ManaProduce::AnyColor),
                    ["Combo", "Any"] => Some(ManaProduce::Combination {
                        of: colors(),
                        count: n,
                    }),
                    ["Combo", "ColorIdentity"] if n == 1 => Some(ManaProduce::CommanderIdentity),
                    ["Special", "DoubleManaInPool"] if n == 1 && rd.rec.get("Amount").is_none() => {
                        Some(ManaProduce::DoublePool)
                    }
                    // "For each color among [permanents], add one mana of that color"
                    // (Forge's `handleSpecialMana`: the colors of `Defined$ Valid <filter>`,
                    // the matching permanents; none: no mana). D-110.
                    ["Special", "EachColorAmong_Valid", filter] if n == 1 => self
                        .selector(filter)
                        .map(|from| ManaProduce::EachColorAmong { from }),
                    ["Combo", of @ ..] if !of.is_empty() => {
                        match of.iter().map(letter).collect::<Option<Vec<ManaType>>>() {
                            None => None,
                            Some(mut of) => {
                                of.dedup();
                                match (of.as_slice(), n) {
                                    ([one], 1) => Some(ManaProduce::One(*one)),
                                    ([one], n) => Some(ManaProduce::Times {
                                        of: vec![*one],
                                        count: n,
                                    }),
                                    (_, 1) => Some(ManaProduce::OneOf(of)),
                                    (_, n) => Some(ManaProduce::Combination { of, count: n }),
                                }
                            }
                        }
                    }
                    // Fixed mana: "C C", "G" with `Amount$ 3`, "U B", "C C R".
                    [_, ..] => match words.iter().map(letter).collect::<Option<Vec<ManaType>>>() {
                        None => None,
                        Some(all) => {
                            let all: Vec<ManaType> =
                                (0..n).flat_map(|_| all.iter().copied()).collect();
                            match all.as_slice() {
                                [one] => Some(ManaProduce::One(*one)),
                                [first, ..] if all.iter().all(|t| t == first) => {
                                    Some(ManaProduce::Times {
                                        of: vec![*first],
                                        count: all.len() as u32,
                                    })
                                }
                                _ => Some(ManaProduce::Fixed(all)),
                            }
                        }
                    },
                    [] => None,
                },
                (None, None) => None,
            }
        };
        // "Activate only if you control …".
        let only_if = match (self.activation_condition(&rd)?, rd.get("PlayerTurn")) {
            (only_if, None) => Some(only_if),
            (None, Some("True")) if once_each_turn => Some(Some(Condition::YourTurn)),
            _ => {
                self.block("Mana:turn restriction");
                return None;
            }
        };
        // "Spend this mana only to cast … spells / activate abilities of …".
        let spend = match rd.get("RestrictValid") {
            None => Some(None),
            Some(text) => self.mana_restriction(text).map(Some),
        };
        // What spending the mana does (CR 106.6, D-110). Forge's `cannotCounterPaidWith`:
        // `True`, or a filter the card paid for must match ("!Permanent": a spell that is
        // not a permanent spell — an instant or sorcery, CR 110.4, 110.4b, 305.9).
        let uncounterable = match rd.get("AddsNoCounter") {
            None => Some(None),
            Some("True") => Some(Some(Selector::default())),
            Some("!Permanent") => Some(Some(Selector {
                types: vec![CardType::Instant, CardType::Sorcery],
                ..Selector::default()
            })),
            Some(other) => {
                self.block(format!("Mana:AddsNoCounter {}", shape(other)));
                None
            }
        };
        let haste = match (
            rd.get("AddsKeywords"),
            rd.get("AddsKeywordsValid"),
            rd.get("AddsKeywordsUntil"),
        ) {
            (None, None, None) => None,
            (Some("Haste"), Some(valid), until @ (None | Some("UntilEOT"))) => {
                let mut spells = Selector {
                    types: vec![CardType::Creature],
                    ..Selector::default()
                };
                if valid != "Spell.Creature" {
                    if let Some(ty) = valid
                        .strip_prefix("Spell.")
                        .and_then(|t| t.strip_suffix("+Creature"))
                    {
                        spells.subtypes.push(ty.into());
                    } else {
                        self.block("Mana:AddsKeywordsValid");
                        return None;
                    }
                }
                if !crate::validation::costs::mana_haste_filter(&spells) {
                    self.block("Mana:AddsKeywordsValid");
                    return None;
                }
                Some(Box::new(card_model::ManaHaste {
                    spells,
                    until_end_of_turn: until.is_some(),
                }))
            }
            _ => {
                self.block("Mana:AddsKeywords");
                return None;
            }
        };
        let counters = if let Some(text) = rd.get("AddsCounters") {
            let Some((filter, n)) = text.split_once("_P1P1_") else {
                self.block("Mana:AddsCounters needs +1/+1 counters");
                return None;
            };
            let spells = self.selector(filter)?;
            let per_command_cast = spells.commander == Some(true);
            let valid = if per_command_cast {
                self.svar(n) == Some("Count$CommanderCastFromCommandZone")
            } else {
                n == "1"
            };
            if !valid {
                self.block("Mana:AddsCounters amount");
                return None;
            }
            let replacement = self.granted.len() as u16;
            self.granted.push(AbilityDef::Replacement {
                replaces: Replaces::RememberedEnters { per_command_cast },
                with: ReplaceWith::EntersWithCounters {
                    kind: CounterKind::PlusOne,
                    n: 1,
                },
            });
            Some(Box::new(card_model::ManaCounters {
                spells,
                replacement,
            }))
        } else {
            None
        };
        let when_spent = match rd.get("TriggersWhenSpent") {
            None => Some(None),
            Some(name) => self.mana_spent_trigger(name).map(Some),
        };
        // What else it does (CR 605.3b): "This land deals 1 damage to you."
        let then = match rd.get("SubAbility") {
            None => Some(None),
            Some(name) => self.mana_side_effect(name, cost.as_ref()?).map(Some),
        };
        let produced = rd.rec.get("Produced").unwrap_or("").to_string();
        rd.finish(&mut self.blockers);
        let Some(produce) = produce else {
            // Named by the shape (D-102): what isn't built, by what it is.
            let words: Vec<&str> = produced.split_whitespace().collect();
            let name = match words.as_slice() {
                ["Special", what, ..] => format!(
                    "Mana:produced Special {}",
                    what.split('_').next().unwrap_or(what)
                ),
                ["Combo", "AnyDifferent"] => "Mana:produced different colors".to_string(),
                [.., "Chosen"] | ["Chosen", ..] => "Mana:produced chosen".to_string(),
                ["Combo", "ColorID" | "NotedColors"] => {
                    format!("Mana:produced Combo {}", words[1])
                }
                _ => "Mana:produced".to_string(),
            };
            self.block(name);
            return None;
        };
        let (cost, only_if, spend, then) = (cost?, only_if?, spend?, then?);
        let riders = card_model::ManaRiders {
            uncounterable: uncounterable?,
            when_spent: when_spent?,
            haste,
            counters,
        };
        // D-239. The choice has to leave all other taps payable, including
        // the outer cost. Other payment and yield choices need a joint plan.
        if cost.tap_others.is_some()
            && (!crate::validation::costs::mana_tap_cost(&cost, &produce)
                || only_if.is_some()
                || then.is_some()
                || !riders.is_none()
                || spend.as_ref().is_some_and(|r| r.cant_cast_nonartifact))
        {
            self.block("Mana:cost tapXType combination");
            return None;
        }
        if cost.forage
            && (!crate::validation::costs::mana_forage(&cost, &produce)
                || once_each_turn
                || instant_speed
                || only_if.is_some()
                || then.is_some()
                || spend.is_some()
                || !riders.is_none())
        {
            self.block("Mana:tap and forage needs a fixed combination");
            return None;
        }
        if cost.choice_x.is_some()
            && (!crate::validation::costs::mana_tap_tokens(&cost, &produce)
                || once_each_turn
                || instant_speed
                || only_if.is_some()
                || then.is_some()
                || spend.is_some()
                || !riders.is_none())
        {
            self.block("Mana:variable token price needs matching X production");
            return None;
        }
        if cost.remove_x_counters.is_some()
            && (!crate::validation::costs::mana_counter_x(&cost, &produce)
                || once_each_turn
                || instant_speed
                || only_if.is_some()
                || then.is_some()
                || !riders.is_none())
        {
            self.block("Mana:variable counter price requires matching X production");
            return None;
        }
        let counters = cost.energy > 0 || cost.remove_counters.is_some();
        if counters
            && (!crate::validation::costs::mana_counter_cost(&cost, &produce)
                || only_if.is_some()
                || then
                    .as_ref()
                    .is_some_and(|e| !cost.sacrifice_after_last_counter(e))
                || !riders.is_none())
        {
            self.block("Mana:cost counters");
            return None;
        }
        // D-139. Mana-producing activations happen inside the planner,
        // which cannot announce life in place of a colored symbol.
        if cost.mana.as_ref().is_some_and(ManaCost::has_phyrexian) {
            self.block("Mana:cost Phyrexian");
            return None;
        }
        // D-066: `{T}` or a sacrifice, maybe mana and life; one permanent sacrificed.
        let uses_up = counters
            || cost.tap
            || cost.tap_others.is_some()
            || cost.sacrifice_self
            || cost.sacrifice.is_some();
        if matches!(produce, ManaProduce::SacrificedLand)
            && (!crate::validation::costs::mana_sacrificed_land(&cost)
                || once_each_turn
                || instant_speed
                || spend.is_some()
                || then.is_some()
                || only_if.is_some()
                || !riders.is_none())
        {
            self.block("Mana:expected one sacrificed land");
            return None;
        }
        if produce.counts_sacrificed_value()
            && (!crate::validation::costs::mana_sacrifice_value(&cost, &produce)
                || then.is_some()
                || only_if.is_some()
                || !riders.is_none())
        {
            self.block("Mana:one chosen sacrifice for mana value");
            return None;
        }
        let exile = crate::validation::costs::mana_creature_exile(&cost, &produce);
        if matches!(produce, ManaProduce::ExiledCreaturePlusOne)
            && (!exile || then.is_some() || only_if.is_some() || !riders.is_none())
        {
            self.block("Mana:exiled creature amount");
            return None;
        }
        let plain = then.is_none() && only_if.is_none() && spend.is_none() && riders.is_none();
        let discards = plain && crate::validation::costs::mana_discard_cost(&cost, &produce);
        let other = (cost.discard.is_some() && !discards)
            || cost.discard_self
            || cost.exile_self
            || cost.exiles_or_returns_source()
            || (cost.exile_permanents.is_some() && !exile)
            || cost.exile_from_hand.is_some()
            || cost.return_to_hand.is_some()
            || (cost.exile_from_graveyard.is_some()
                && (!crate::validation::costs::mana_graveyard_exile(&cost, &produce)
                    || once_each_turn
                    || instant_speed
                    || only_if.is_some()
                    || then.is_some()
                    || spend.is_some()
                    || riders.uncounterable.is_some()
                    || riders.haste.is_some()
                    || riders.counters.is_some()));
        let repeated = (crate::validation::costs::mana_filter(&cost, &produce)
            || crate::validation::costs::mana_life_cost(&cost, &produce)
            || discards)
            && plain;
        if once_each_turn
            && !cost.only_mana()
            && !crate::validation::costs::mana_counter_limit(&cost, &produce)
        {
            self.block("Mana:per-turn limit with other costs");
            return None;
        }
        if (!uses_up && !repeated && !once_each_turn && !exile)
            || other
            || cost.mana.as_ref().is_some_and(|m| m.has_x())
        {
            self.block("Mana:cost");
            return None;
        }
        if cost.sacrifice.as_ref().is_some_and(|ch| ch.count != 1) {
            self.block("Mana:cost sacrifice N");
            return None;
        }
        if matches!(produce, ManaProduce::Counted { .. })
            && (cost.sacrifice_self || cost.sacrifice.is_some())
            && !crate::validation::costs::mana_from_sacrificed_counters(&produce, &cost)
            && !produce.counts_sacrificed_value()
        {
            self.block("Mana:counted with sacrifice");
            return None;
        }
        Some(AbilityDef::Mana {
            instant_speed,
            once_each_turn,
            cost,
            produce,
            only_if,
            spend,
            then,
            riders,
        })
    }

    /// `TriggersWhenSpent$ <SVar>` of a mana ability (Forge's `AbilityManaPart::
    /// addTriggersWhenSpent`: the trigger is registered for this turn, remembering the
    /// spell the mana paid for; it fires as that spell becomes cast if it matches). By CR
    /// 106.6 / 603.7a a delayed triggered ability each unit carries: "When that mana is
    /// spent to cast [a spell], [effect]" — a granted `Trigger::ManaSpent` (D-110). Only
    /// the mana's own player. D-1659 also copies an activation.
    fn mana_spent_trigger(&mut self, name: &str) -> Option<u16> {
        let rec = self.sub(name)?;
        let rd = Rd::new(rec, "TriggersWhenSpent");
        if rd.get("Mode") == Some("SpellAbilityCast") {
            let Some(exec) = rd.get("Execute") else {
                self.block("Mana:missing delayed copy instruction");
                return None;
            };
            if rd.get("ValidSA") != Some("Spell,Activated")
                || rd.get("ValidActivatingPlayer") != Some("You")
                || require_fields(
                    self.sub(exec)?,
                    &[
                        ("DB", "CopySpellAbility"),
                        ("Defined", "TriggeredSpellAbility"),
                        ("MayChooseTarget", "True"),
                    ],
                )
                .is_none()
            {
                self.block("Mana:unsupported delayed spell or ability copy");
                return None;
            }
            rd.get("TriggerDescription");
            rd.finish(&mut self.blockers);
            // Only the stack reference is shared with cast triggers.
            let ctx = TrigCtx {
                spell: true,
                ..TrigCtx::default()
            };
            return self.linked_trigger(exec, Trigger::ManaSpentOnSpellOrAbility, ctx);
        }
        if rd.get("Mode") != Some("SpellCast") {
            self.block(format!(
                "Mana:TriggersWhenSpent mode {}",
                rd.rec.get("Mode").unwrap_or("?")
            ));
            return None;
        }
        // Only the player who spends the mana casts that spell.
        if !matches!(rd.get("ValidActivatingPlayer"), None | Some("You")) {
            self.block("Mana:TriggersWhenSpent player");
            return None;
        }
        rd.get("TriggerDescription");
        // "A creature spell that shares a creature type with your commander" (CR 903.3e).
        let valid = rd.get("ValidCard").unwrap_or("Card");
        let (valid, shares) = match valid.strip_suffix(".sharesCreatureTypeWith Commander") {
            Some(rest) => (rest, true),
            None => (valid, false),
        };
        // Alternatives separated by `,` ("Instant,Sorcery", "Instant.Red,Sorcery.Red"): any.
        let mut spells = Vec::new();
        for w in valid.split(',').map(str::trim) {
            match (w, card_type(w)) {
                // "Card" among them: any spell.
                ("Card", _) => {
                    spells = vec![Selector::default()];
                    break;
                }
                (_, Some(t)) => spells.push(Selector {
                    types: vec![t],
                    ..Selector::default()
                }),
                (w, None) => {
                    let saved = self.blockers.clone();
                    match self.alt(w) {
                        // Whose spell it is: the spender's.
                        Some(Alt::Sel(mut s))
                            if matches!(s.controller, Who::Any | Who::You) && !s.other =>
                        {
                            s.controller = Who::Any;
                            spells.push(s);
                        }
                        _ => {
                            self.blockers = saved;
                            self.block(format!("Mana:TriggersWhenSpent card {}", shape(w)));
                            return None;
                        }
                    }
                }
            }
        }
        if spells.iter().any(|s| *s == Selector::default()) {
            spells.clear();
        }
        let exec = rd.get("Execute").unwrap_or("");
        rd.finish(&mut self.blockers);
        // Its effect is about "that spell" as a cast trigger's is.
        let cast = Trigger::Cast {
            by: Who::You,
            types: Vec::new(),
            spells: Vec::new(),
            nth: None,
            copies: false,
        };
        self.linked_trigger(
            exec,
            Trigger::ManaSpent {
                spells,
                shares_type_with_commander: shares,
            },
            TrigCtx::of(&cast),
        )
    }

    /// The `SubAbility$` of a mana ability: what it also does as it resolves. CR 605.1a /
    /// 605.5a: with a target, or moving a card to or from a library, it would not be a
    /// mana ability. Validate the extra instruction against the
    /// actual cost (D-066, D-757).
    fn mana_side_effect(&mut self, name: &str, cost: &Cost) -> Option<Effect> {
        let rec = self.sub(name)?;
        let api = rec.head().map(|h| h.1).unwrap_or("?");
        // CR 605.3b. One battlefield count after producing mana.
        // A permanent matching multiple alternatives still counts once.
        if rec.head() == Some(("DB", "GainLife"))
            && let Some(present) = rec.get("ConditionPresent")
            && let Some(n) = rec.get("LifeAmount")
            && require_fields(
                rec,
                &[
                    ("DB", "GainLife"),
                    ("ConditionPresent", present),
                    ("LifeAmount", n),
                ],
            )
            .is_some()
            && let Some(amount) = positive_keyword_number(n)
        {
            let what = self.permanent_selector(present)?;
            let effect = Effect::If {
                test: Condition::Control { what, at_least: 1 },
                then: Box::new(Effect::GainLife {
                    who: PlayerRef::You,
                    amount: Amount::Fixed(amount),
                }),
            };
            if !crate::validation::costs::mana_side_effect(&effect, cost) {
                self.block("Mana:unsupported conditional life gain");
                return None;
            }
            return Some(effect);
        }
        if rec.head() == Some(("DB", "Effect")) {
            if *cost
                == (Cost {
                    tap: true,
                    ..Cost::default()
                })
                && let Some(mode) = self.next_cast_entry(rec, "DB", true)
            {
                return Some(mode.effect);
            }
            self.block("Mana:sub unsupported next-cast effect");
            return None;
        }
        if rec.head() == Some(("DB", "Sacrifice")) {
            let rd = Rd::new(rec, "mana Sacrifice");
            let kind = rd
                .get("ConditionPresent")
                .and_then(|s| s.strip_prefix("Card.Self+counters_EQ0_"))
                .and_then(|k| self.counter_kind(Some(k)));
            let own = rd.get("SacValid") == Some("Self");
            rd.finish(&mut self.blockers);
            if own && let Some(kind) = kind {
                let effect = Effect::If {
                    test: Condition::Compare {
                        amount: Amount::CountersOnThis(kind),
                        cmp: Cmp::Exactly,
                        n: 0,
                    },
                    then: Box::new(Effect::SacrificeIt { what: ObjRef::This }),
                };
                if cost.sacrifice_after_last_counter(&effect) {
                    return Some(effect);
                }
            }
            self.block("Mana:sub Sacrifice form");
            return None;
        }
        if !matches!(
            api,
            "DealDamage" | "LoseLife" | "GainLife" | "PutCounter" | "RemoveCounter" | "RollDice"
        ) {
            self.block(format!("Mana:sub {api}"));
            return None;
        }
        let mode = self.mode(rec, false, "DB", false)?;
        if !mode.targets.is_empty() {
            self.block("Mana:sub with a target");
            return None;
        }
        // D-1621. A local X used once by this instruction is
        // independent of the cost currently being paid.
        let effect = if let Effect::Seq(v) = &mode.effect
            && let [
                Effect::SetX(n @ Amount::IfAtLeast { .. }),
                Effect::LoseLife {
                    who,
                    amount: Amount::X,
                },
            ] = v.as_slice()
        {
            Effect::LoseLife {
                who: *who,
                amount: n.clone(),
            }
        } else {
            mode.effect
        };
        if !crate::validation::costs::mana_side_effect(&effect, cost) {
            self.block(format!("Mana:sub {api} form"));
            return None;
        }
        Some(effect)
    }
}
