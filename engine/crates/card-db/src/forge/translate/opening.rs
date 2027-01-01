//! CR 103.6. Optional actions taken after the last mulligan, before
//! the first turn. Only a reveal creates a delayed trigger.
use super::{Rd, Record, TrigCtx, Tx, positive_keyword_number, require_fields};
use card_model::{
    AbilityDef, Amount, Body, CardDest, Effect, Mode, PlayerRef, Take, Trigger, TriggerStep, Who,
};

impl<'a> Tx<'a> {
    /// D-1539. Distinguish the first upkeep of the game from the
    /// revealing player's own first upkeep or first main phase.
    fn opening_reveal(&mut self, record: &'a Record) -> Option<AbilityDef> {
        let next = record.get("SubAbility")?;
        require_fields(
            record,
            &[
                ("DB", "Reveal"),
                ("RevealDefined", "Self"),
                ("SubAbility", next),
            ],
        )?;
        let grant = self.sub(next)?;
        let key = grant.get("Triggers")?;
        let trigger = self.sub(key)?;
        let name = trigger.get("Execute")?;
        let phase = trigger.get("Phase")?;
        let mut link = vec![("DB", "Effect"), ("Triggers", key)];
        let mut fields = vec![
            ("Mode", "Phase"),
            ("Phase", phase),
            ("Execute", name),
            ("OneOff", "True"),
        ];
        let whose = if trigger.get("ValidPlayer").is_some() {
            fields.push(("ValidPlayer", "You"));
            link.push(("Duration", "Permanent"));
            Who::You
        } else {
            Who::Any
        };
        require_fields(grant, &link)?;
        require_fields(trigger, &fields)?;
        let step = match phase {
            "Upkeep" => TriggerStep::Upkeep,
            "Main1" if whose == Who::You => TriggerStep::PrecombatMain,
            _ => return None,
        };
        let when = Trigger::BeginningOf { step, whose };
        let exec = self.sub(name)?;
        let body = if exec.head() == Some(("DB", "Dig")) {
            let count = exec.get("DigNum")?;
            require_fields(
                exec,
                &[
                    ("DB", "Dig"),
                    ("DigNum", count),
                    ("DestinationZone", "Library"),
                    ("DestinationZone2", "Exile"),
                    ("ChangeNum", "1"),
                    ("LibraryPosition", "0"),
                    ("Optional", "True"),
                ],
            )?;
            Body::Effect(Mode {
                targets: vec![],
                groups: vec![],
                effect: Effect::Dig {
                    who: PlayerRef::You,
                    count: Amount::Fixed(positive_keyword_number(count)?),
                    cards: vec![],
                    reveal: false,
                    reveal_taken: false,
                    take: Take::UpTo(1),
                    to: CardDest::LibraryTop,
                    rest: CardDest::Exile,
                    rest_random: false,
                    note_revealed: false,
                    attach_equipment: false,
                    entry_counters: None,
                },
            })
        } else {
            if !matches!(
                exec.head(),
                Some((
                    "DB",
                    "Scry" | "Mill" | "Mana" | "LoseLife" | "Token" | "SetLife"
                ))
            ) {
                return None;
            }
            let saved = (self.in_trigger, self.in_delayed, self.trig, self.memory);
            self.in_trigger = true;
            self.in_delayed = true;
            self.trig = TrigCtx::of(&when);
            let result = self.body(exec, true, "DB");
            (self.in_trigger, self.in_delayed, self.trig, self.memory) = saved;
            result?
        };
        let ability = AbilityDef::Triggered {
            when,
            intervening_if: None,
            body,
            once_each_turn: false,
        };
        ability.opening_trigger()?;
        let trigger = u16::try_from(self.granted.len()).ok()?;
        self.granted.push(ability);
        Some(AbilityDef::RevealOpening { trigger })
    }

    /// CR 103.6a. A move of this card, optionally with one counter
    /// and a mandatory exile. Revealing a card uses different rules.
    pub(super) fn opening_action(&mut self, text: &str) -> Option<AbilityDef> {
        let (name, not_first) = match text.split_once(':') {
            None => (text, false),
            Some((name, "!PlayFirst")) => (name, true),
            _ => return None,
        };
        let first = self.sub(name)?;
        if !not_first && first.head() == Some(("DB", "Reveal")) {
            return self.opening_reveal(first);
        }
        let enter = Rd::new(first, "opening ChangeZone");
        if enter.rec.head() != Some(("DB", "ChangeZone"))
            || enter.get("Defined") != Some("Self")
            || enter.get("Origin") != Some("Hand")
            || enter.get("Destination") != Some("Battlefield")
        {
            return None;
        }
        let sub = enter.get("SubAbility");
        enter.finish(&mut self.blockers);
        let counter_then_exile = if let Some(sub) = sub {
            let put = Rd::new(self.sub(sub)?, "opening PutCounter");
            if put.rec.head() != Some(("DB", "PutCounter"))
                || put.get("Defined") != Some("Self")
                || put.get("CounterNum") != Some("1")
            {
                return None;
            }
            let kind = self.counter_kind(put.get("CounterType"))?;
            let exile = Rd::new(self.sub(put.get("SubAbility")?)?, "opening exile");
            put.finish(&mut self.blockers);
            if exile.rec.head() != Some(("DB", "ChangeZone"))
                || exile.get("Origin") != Some("Hand")
                || exile.get("Destination") != Some("Exile")
                || exile.get("ChangeType") != Some("Card")
                || exile.get("ChangeNum") != Some("1")
                || exile.get("Mandatory") != Some("True")
            {
                return None;
            }
            exile.finish(&mut self.blockers);
            Some(kind)
        } else {
            None
        };
        Some(AbilityDef::BeginOnBattlefield {
            not_first,
            counter_then_exile,
        })
    }
}
