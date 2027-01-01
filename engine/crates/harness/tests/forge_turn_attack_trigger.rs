//! D-2141. Multi-turn attack listener and the clauses on a transforming card.
use card_model::{CounterKind as C, describe::rules_text};
use engine_core::{
    ChoiceKind, GameConfig, ObjectId, OptionDesc, PlayerId, Response, testing::Scenario,
    turn::Step, zones::Zone::*,
};
use harness::{forge_test_blockers, forge_test_catalog, load_json, save_json, script::Script};
const A: PlayerId = PlayerId(0);
const B: PlayerId = PlayerId(1);
const FRONT: &str = "Test Pond Diviner";
const BACK: &str = "Test Pond Mystic";
const CARD: &str = r#"Name:Test Pond Diviner
ManaCost:U
Types:Legendary Creature Bird Wizard
PT:1/2
T:Mode$ Drawn | ValidCard$ Card.YouCtrl | Number$ 3 | TriggerZones$ Battlefield | Execute$ Out | TriggerDescription$ Text.
SVar:Out:DB$ ChangeZone | Origin$ Battlefield | Destination$ Exile | RememberChanged$ True | SubAbility$ Back
SVar:Back:DB$ ChangeZone | Defined$ Remembered | Origin$ Exile | Destination$ Battlefield | Transformed$ True | ForgetOtherRemembered$ True | SubAbility$ Reset
SVar:Reset:DB$ Cleanup | ClearRemembered$ True
AlternateMode:DoubleFaced
Oracle:When you draw your third card in a turn, exile this creature, then return it to the battlefield transformed under its owner's control.

ALTERNATE

Name:Test Pond Mystic
ManaCost:no cost
Colors:green,blue
Types:Legendary Planeswalker Pond
Loyalty:5
A:AB$ Effect | Cost$ AddCounter<1/LOYALTY> | Planeswalker$ True | Triggers$ Watch | Duration$ UntilYourNextTurn | SpellDescription$ Text.
SVar:Watch:Mode$ Attacks | ValidCard$ Creature.OppCtrl | Attacked$ You,Planeswalker.YouCtrl | TriggerZones$ Command | Execute$ Restrain | TriggerDescription$ Text.
SVar:Restrain:DB$ Pump | Defined$ TriggeredAttackerLKICopy | NumAtt$ -2
A:AB$ ChangeZone | Cost$ SubCounter<2/LOYALTY> | Planeswalker$ True | Origin$ Graveyard | Destination$ Hand | ValidTgts$ Instant.YouCtrl,Sorcery.YouCtrl | RememberTargets$ True | SubAbility$ Reward | SpellDescription$ Text.
SVar:Reward:DB$ Mana | Produced$ Any | ConditionDefined$ Remembered | ConditionPresent$ Card.Green | ConditionCompare$ GE1 | SubAbility$ Clear
SVar:Clear:DB$ Cleanup | ClearRemembered$ True
A:AB$ Draw | Cost$ SubCounter<5/LOYALTY> | Planeswalker$ True | Ultimate$ True | NumCards$ X | SubAbility$ Prize | SpellDescription$ Text.
SVar:Prize:DB$ Effect | Name$ Emblem — Test Pond Mystic | StaticAbilities$ Free | Stackable$ False | Duration$ Permanent
SVar:Free:Mode$ Continuous | Affected$ You | SetMaxHandSize$ Unlimited | Description$ You have no maximum hand size.
SVar:X:Count$ValidLibrary Card.YouOwn/HalfUp
Oracle:[+1]: Until your next turn, whenever a creature an opponent controls attacks you or a planeswalker you control, it gets -2/-0 until end of turn.\n[-2]: Return target instant or sorcery card from your graveyard to your hand. If it's a green card, add one mana of any color.\n[-5]: Draw cards equal to half the number of cards in your library, rounded up. You get an emblem with "You have no maximum hand size.""#;

const D: PlayerId = PlayerId(2);
const DRAW: &str = "Name:Test Pond Study\nManaCost:0\nTypes:Instant\nA:SP$ Draw | NumCards$ 3 | SpellDescription$ Text.\nOracle:Text.";
const GREEN: &str = "Name:Test Moss Remedy\nManaCost:G U\nTypes:Sorcery\nA:SP$ GainLife | LifeAmount$ 2 | SpellDescription$ Text.\nOracle:Text.";
const KILL: &str = "Name:Test Pond Drain\nManaCost:0\nTypes:Instant\nA:SP$ Destroy | ValidTgts$ Permanent | SpellDescription$ Text.\nOracle:Text.";
const EXILE: &str = "Name:Test Pond Purge\nManaCost:0\nTypes:Instant\nA:SP$ ChangeZone | Origin$ Graveyard | Destination$ Exile | ValidTgts$ Card | SpellDescription$ Text.\nOracle:Text.";
const RAT: &str = "Name:Test Pond Rat\nManaCost:2\nTypes:Creature Rat\nPT:4/2\nOracle:";
fn scene() -> Scenario {
    let mut sc = Scenario::new(
        GameConfig::free_for_all(3),
        forge_test_catalog(&[CARD, DRAW, GREEN, KILL, EXILE, RAT], &[]),
        2141,
    );
    sc.turn(A, Step::PostcombatMain);
    for p in [A, B, D] {
        sc.library(p, "Forest", 12);
    }
    sc.card(A, Battlefield, FRONT);
    sc.card(A, Hand, "Test Pond Study");
    sc
}
fn transform(sc: Scenario) -> (Script, ObjectId) {
    let mut s = Script::new(sc.build());
    s.cast("Test Pond Study").pass_all();
    assert_eq!(s.st.stack.len(), 1);
    s.pass_all();
    let id = s.find(A, Battlefield, BACK).unwrap();
    assert_eq!(s.st.object(id).counters_of(C::LOYALTY), 5);
    (s, id)
}
fn activate(s: &mut Script, id: ObjectId, index: u16) {
    s.pick("loyalty ability",|_,o|matches!(o,OptionDesc::ActivateAbility{source,ability} if *source==id && ability.index==index+1));
}
fn until(s: &mut Script, player: PlayerId, step: Step) {
    for _ in 0..180 {
        if s.st.turn.active == player && s.st.turn.step == step && s.kind() == ChoiceKind::Priority
        {
            return;
        }
        match s.kind() {
            ChoiceKind::Priority => s.pass(),
            ChoiceKind::DeclareAttackers | ChoiceKind::DeclareBlockers => {
                s.respond(Response::Pick(vec![]))
            }
            other => panic!("unexpected {other:?}"),
        };
    }
    panic!("failed to reach {step:?}");
}
#[test]
fn protect_player_or_a_walker_but_not_a_different_defender_and_expire_before_untap() {
    use engine_core::layers::chars;
    let mut sc = scene();
    let rats = sc.cards(B, Battlefield, &["Test Pond Rat"; 3]);
    sc.card(A, Hand, "Test Pond Drain");
    let (mut s, id) = transform(sc);
    let text = rules_text(s.st.card_def(id)).join(" ");
    assert!(
        text.to_lowercase().contains("until your next turn")
            && text.contains("planeswalker you control"),
        "{text}"
    );
    activate(&mut s, id, 0);
    s.pass_all();
    assert_eq!(s.st.delayed.len(), 1);
    until(&mut s, B, Step::BeginningOfCombat);
    s.pass_all();
    assert_eq!(s.kind(), ChoiceKind::DeclareAttackers);
    while s.kind() == ChoiceKind::DeclareAttackers {
        let picked = s
            .options()
            .iter()
            .enumerate()
            .filter_map(|(i, o)| match o {
                OptionDesc::Attack { attacker, defender }
                    if (*attacker == rats[0] && *defender == A)
                        || (*attacker == rats[2] && *defender == D) =>
                {
                    Some(i)
                }
                OptionDesc::AttackPlaneswalker {
                    attacker,
                    planeswalker,
                } if *attacker == rats[1] && *planeswalker == id => Some(i),
                _ => None,
            })
            .collect();
        s.respond(Response::Pick(picked));
    }
    if s.kind() == ChoiceKind::OrderTriggers {
        s.respond(Response::Order(vec![0, 1]));
    }
    assert_eq!(s.st.stack.len(), 2);
    s.pass_all().pass_all();
    assert_eq!(
        [0, 1, 2].map(|i| chars(&s.st, rats[i]).power),
        [Some(2), Some(2), Some(4)]
    );
    until(&mut s, D, Step::Upkeep);
    assert_eq!(s.st.delayed.len(), 1);
    assert_eq!(chars(&s.st, rats[0]).power, Some(4));
    until(&mut s, A, Step::Upkeep);
    assert!(s.st.delayed.is_empty());
}
#[test]
fn delayed_ability_remains_after_the_source_leaves_and_reload() {
    use engine_core::layers::chars;
    let mut sc = scene();
    let rat = sc.card(D, Battlefield, "Test Pond Rat");
    sc.card(A, Hand, "Test Pond Drain");
    let (mut s, id) = transform(sc);
    activate(&mut s, id, 0);
    s.cast("Test Pond Drain")
        .target_object(id)
        .pass_all()
        .pass_all();
    assert!(!s.st.still_there(id));
    let mut saved = Script::new(load_json(&save_json(&s.st)).unwrap());
    for g in [&mut s, &mut saved] {
        until(g, D, Step::BeginningOfCombat);
        g.pass_all();
        g.pick(
            "attack",
            |_, o| matches!(o,OptionDesc::Attack{defender,..} if *defender==A),
        );
        assert_eq!(g.st.stack.len(), 1);
        g.pass_all();
        assert_eq!(chars(&g.st, rat).power, Some(2));
    }
    assert_eq!(s.st.state_hash(), saved.st.state_hash());
}
#[test]
fn graveyard_recovery_uses_the_legal_targets_color_before_moving() {
    for (name, removed) in [
        ("Test Moss Remedy", false),
        ("Test Pond Drain", false),
        ("Test Moss Remedy", true),
    ] {
        let mut sc = scene();
        let target = sc.card(A, Graveyard, name);
        sc.card(A, Hand, "Test Pond Purge");
        let (mut s, id) = transform(sc);
        activate(&mut s, id, 1);
        s.target_object(target);
        if removed {
            s.cast("Test Pond Purge").target_object(target).pass_all();
        }
        s.pass_all();
        if name == "Test Moss Remedy" && !removed {
            s.pick("blue", |_, o| {
                matches!(
                    o,
                    OptionDesc::Mana {
                        mana: engine_core::mana::ManaType::Blue
                    }
                )
            });
            assert_eq!(s.st.player(A).mana_pool.total(), 1);
        } else {
            assert_eq!(s.kind(), ChoiceKind::Priority);
            assert_eq!(s.st.player(A).mana_pool.total(), 0);
        }
        assert_eq!(s.find(A, Hand, name).is_some(), !removed);
    }
}
#[test]
fn ultimate_draws_rounded_up_then_creates_the_emblem() {
    let (mut s, id) = transform(scene());
    let before = s.st.zones.hands[A.index()].len();
    activate(&mut s, id, 2);
    assert!(!s.st.still_there(id));
    s.pass_all();
    assert_eq!(s.st.zones.hands[A.index()].len() - before, 5);
    assert_eq!(engine_core::players::max_hand_size(&s.st, A), None);
    assert_eq!(engine_core::players::max_hand_size(&s.st, B), Some(7));
}
#[test]
fn unsupported_ends_and_unrelated_recipients_still_block() {
    assert!(forge_test_blockers(CARD).is_empty());
    for bad in [
        CARD.replace("UntilYourNextTurn", "UntilTheEndOfYourNextTurn"),
        CARD.replace("UntilYourNextTurn", "UntilHostLeavesPlay"),
        CARD.replace("Triggers$ Watch", "Triggers$ Watch | RememberObjects$ Self"),
        CARD.replace("TriggeredAttackerLKICopy", "TriggeredPlayer"),
        CARD.replace(
            "Attacked$ You,Planeswalker.YouCtrl",
            "Attacked$ You,Artifact.YouCtrl",
        ),
    ] {
        assert!(!forge_test_blockers(&bad).is_empty(), "{bad}");
    }
}

#[test]
fn a_commander_replacement_changes_the_destination_but_not_the_targets_color() {
    let walker = CARD
        .replace("Instant.YouCtrl,Sorcery.YouCtrl", "Creature.YouCtrl")
        .replace("instant or sorcery", "creature");
    let leader =
        "Name:Test Pond Leader\nManaCost:2 G\nTypes:Legendary Creature Bird\nPT:2/2\nOracle:";
    let mut sc = Scenario::new(
        GameConfig::commander(2),
        forge_test_catalog(&[&walker, leader, DRAW], &[]),
        2141,
    );
    sc.turn(A, Step::PostcombatMain);
    for p in [A, B] {
        sc.library(p, "Forest", 8);
    }
    sc.card(A, Battlefield, FRONT);
    sc.card(A, Hand, "Test Pond Study");
    let target = sc.commander(A, Graveyard, "Test Pond Leader");
    let (mut s, id) = transform(sc);
    activate(&mut s, id, 1);
    s.target_object(target).pass_all();
    assert_eq!(s.kind(), ChoiceKind::ChooseReplacement);
    s.pick("move to command", |_, o| *o == OptionDesc::Accept);
    assert!(s.find(A, Command, "Test Pond Leader").is_some());
    s.pick("green", |_, o| {
        matches!(
            o,
            OptionDesc::Mana {
                mana: engine_core::mana::ManaType::Green
            }
        )
    });
    assert_eq!(s.st.player(A).mana_pool.total(), 1);
}
#[test]
fn a_resolved_spell_can_watch_each_creature_tapped_on_later_turns() {
    const WATCH: &str = "Name:Test Pond Net\nManaCost:0\nTypes:Sorcery\n\
        A:SP$ Effect | Triggers$ Observe | Duration$ UntilYourNextTurn | SpellDescription$ Text.\n\
        SVar:Observe:Mode$ Taps | ValidCard$ Creature | Execute$ Kill | TriggerDescription$ Text.\n\
        SVar:Kill:DB$ Destroy | Defined$ TriggeredCardLKICopy\nOracle:Text.";
    let mut sc = Scenario::new(
        GameConfig::free_for_all(3),
        forge_test_catalog(&[WATCH, RAT], &[]),
        2141,
    );
    sc.turn(A, Step::PostcombatMain);
    for p in [A, B, D] {
        sc.library(p, "Forest", 8);
    }
    sc.card(A, Hand, "Test Pond Net");
    let first = sc.card(B, Battlefield, "Test Pond Rat");
    let second = sc.card(D, Battlefield, "Test Pond Rat");
    let mut s = Script::new(sc.build());
    s.cast("Test Pond Net").pass_all();
    for (p, rat) in [(B, first), (D, second)] {
        until(&mut s, p, Step::BeginningOfCombat);
        s.pass_all();
        s.pick(
            "tap to attack",
            |_, o| matches!(o,OptionDesc::Attack{defender,..} if *defender==A),
        );
        assert!(s.st.still_there(rat));
        assert_eq!(s.st.stack.len(), 1);
        s.pass_all();
        assert!(!s.st.still_there(rat));
    }
}
#[test]
fn a_spell_listener_requires_the_correct_caster_and_kind_and_uses_the_stack_value() {
    const WATCH: &str = "Name:Test Pond Watch\nManaCost:0\nTypes:Sorcery\n\
        A:SP$ Effect | Triggers$ Observe | Duration$ UntilYourNextTurn | SpellDescription$ Text.\n\
        SVar:Observe:Mode$ SpellCast | ValidCard$ Instant,Sorcery | ValidActivatingPlayer$ You | Execute$ Whisper | TriggerDescription$ Text.\n\
        SVar:Whisper:DB$ Mill | NumCards$ X | ValidTgts$ Player\nSVar:X:TriggeredSpellAbility$CardManaCostLKI\nOracle:Text.";
    const CALL: &str = "Name:Test Pond Cry\nManaCost:1\nTypes:Instant\nA:SP$ GainLife | LifeAmount$ 3 | SpellDescription$ Text.\nOracle:Text.";
    let mut sc = Scenario::new(
        GameConfig::free_for_all(2),
        forge_test_catalog(&[WATCH, CALL], &[]),
        2141,
    );
    sc.turn(A, Step::PostcombatMain);
    for p in [A, B] {
        sc.library(p, "Forest", 8);
        sc.card(p, Hand, "Test Pond Cry");
        sc.card(p, Battlefield, "Forest");
    }
    sc.card(A, Hand, "Test Pond Watch");
    let mut s = Script::new(sc.build());
    s.cast("Test Pond Watch").pass_all();
    until(&mut s, B, Step::Upkeep);
    s.cast("Test Pond Cry").pay();
    assert_eq!(s.st.stack.len(), 1);
    s.pass_all().pass();
    s.cast("Test Pond Cry").pay().target_player(B);
    assert_eq!(s.st.stack.len(), 2);
    s.pass_all();
    assert!(s.find(B, Graveyard, "Forest").is_some());
}
