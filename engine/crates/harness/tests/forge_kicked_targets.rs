//! D-565. See docs/rules-notes/d565-kicked-targets.md.
use card_model::{Keyword::Indestructible, OptionalCostKind::Kicker, describe::rules_text};
use engine_core::{
    ChoiceKind, Event, GameConfig, ObjectId, OptionDesc, PlayerId, Primitive, Response,
    layers::chars, stack::Target, testing::Scenario, turn::Step, zones::Zone::*,
};
use harness::{forge_test_blockers, forge_test_catalog, load_json, save_json, script::Script};
const A: PlayerId = PlayerId(0);
const B: PlayerId = PlayerId(1);
const SPELL: &str = "Test Split Current";
const CURRENT:&str="Name:Test Split Current
ManaCost:1
Types:Instant
K:Kicker:2
A:SP$ ChangeZone | Origin$ Battlefield | Destination$ Exile | ValidTgts$ Artifact,Enchantment | TargetMin$ Small | TargetMax$ Small | SubAbility$ More | SpellDescription$ Text.
SVar:More:DB$ ChangeZone | Origin$ Battlefield | Destination$ Exile | ValidTgts$ Permanent.nonLand | TargetMin$ Large | TargetMax$ Large | Condition$ Kicked
SVar:Small:Count$Kicked.0.1
SVar:Large:Count$Kicked.1.0
Oracle:Kicker {2}\\nExile target artifact or enchantment. If this spell was kicked, exile target nonland permanent instead.";
const HIDE:&str="Name:Test Split Current
ManaCost:1
Types:Instant
K:Kicker:2
A:SP$ Phases | ValidTgts$ Creature | TargetMin$ Small | TargetMax$ Small | SubAbility$ More | SpellDescription$ Text.
SVar:More:DB$ Phases | ValidTgts$ Player | TargetMin$ Large | TargetMax$ Large | AllValid$ Creature.TargetedPlayerCtrl | Condition$ Kicked
SVar:Small:Count$Kicked.0.1
SVar:Large:Count$Kicked.1.0
Oracle:Kicker {2}\\nTarget creature phases out. If this spell was kicked, each creature target player controls phases out instead.";
const SHELTER:&str="Name:Test Split Current
ManaCost:1
Types:Instant
K:Kicker:2
A:SP$ Pump | ValidTgts$ Creature.YouCtrl | TargetMin$ Small | TargetMax$ Large | KW$ Indestructible | SpellDescription$ Text.
SVar:Small:Count$Kicked.0.1
SVar:Large:Count$Kicked.All.1
SVar:All:Count$Valid Creature.YouCtrl
Oracle:Kicker {2}\\nTarget creature you control gains indestructible until end of turn. If this spell was kicked, any number of target creatures you control gain indestructible until end of turn instead.";
const FOX: &str = "Test River Fox";
const VASE: &str = "Test River Vase";
const THORN: &str = "Test River Thorn";
const COPY: &str = "Test River Echo";
fn setup(body: &str, mana: usize) -> Scenario {
    let fox = "Name:Test River Fox\nManaCost:2\nTypes:Creature Fox\nPT:2/2\nOracle:";
    let vase = "Name:Test River Vase\nManaCost:2\nTypes:Artifact\nOracle:";
    let thorn = "Name:Test River Thorn\nManaCost:3\nTypes:Creature Plant\nPT:2/2\nS:Mode$ RaiseCost | ValidTarget$ Card.Self | Activator$ Player.Opponent | Type$ Spell | Cost$ PayLife<3> | Description$ Text.\nOracle:Text.";
    let copy = "Name:Test River Echo\nManaCost:0\nTypes:Instant\nA:SP$ CopySpellAbility | ValidTgts$ Instant,Sorcery | TargetType$ Spell | MayChooseTarget$ True | SpellDescription$ Text.\nOracle:Copy target spell. You may choose new targets for the copy.";
    let mut sc = Scenario::new(
        GameConfig::commander(2),
        forge_test_catalog(&[body, fox, vase, thorn, copy], &[]),
        565,
    );
    sc.turn(A, Step::PrecombatMain);
    for p in [A, B] {
        sc.library(p, "Forest", 10);
    }
    sc.cards(A, Hand, &[SPELL, COPY]);
    for _ in 0..mana {
        sc.card(A, Battlefield, "Forest");
    }
    sc
}
fn kick(s: &mut Script, paid: bool) {
    assert_eq!(s.kind(), ChoiceKind::PayOptionalCost(Kicker));
    s.pick("kicker", |_, o| {
        if paid {
            matches!(o, OptionDesc::PayCost { .. })
        } else {
            *o == OptionDesc::Decline
        }
    });
}
fn has(s: &Script, id: ObjectId) -> bool {
    s.has(|_, o| {
        *o == OptionDesc::Target {
            target: Target::Object(id),
        }
    })
}
#[test]
fn a_spell_legal_only_with_kicker_requires_both_prices_and_has_no_decline() {
    for mana in [2, 3] {
        for life in [2, 4] {
            let mut sc = setup(CURRENT, mana);
            sc.life(A, life);
            let thorn = sc.card(B, Battlefield, THORN);
            let mut s = Script::new(sc.build());
            let allowed = mana >= 3 && life >= 3;
            assert_eq!(s.can_cast(SPELL), allowed);
            if !allowed {
                continue;
            }
            s.cast(SPELL);
            assert!(!s.options().contains(&OptionDesc::Decline));
            let mut s = Script::new(load_json(&save_json(&s.st)).unwrap());
            kick(&mut s, true);
            s.target_object(thorn).pay().pass_all();
            assert_eq!(s.st.player(A).life, life - 3);
            assert!(s.find(B, Exile, THORN).is_some());
        }
    }
}
#[test]
fn a_copy_uses_the_announced_path_for_new_targets_and_does_not_pay_again() {
    for paid in [false, true] {
        let mut sc = setup(CURRENT, 3);
        let vase = sc.card(B, Battlefield, VASE);
        let another = sc.card(A, Battlefield, VASE);
        let fox = sc.card(B, Battlefield, FOX);
        let mut s = Script::new(sc.build());
        let text = rules_text(s.st.card_def(s.find(A, Hand, SPELL).unwrap())).join(" ");
        assert!(
            text.contains("If this spell was kicked, exile target nonland permanent"),
            "{text}"
        );
        s.cast(SPELL);
        kick(&mut s, paid);
        assert_eq!(has(&s, fox), paid);
        s.target_object(vase).pay();
        let original = s.st.stack[0].id;
        s.cast(COPY).target_object(original).pay().pass_all();
        assert_eq!(has(&s, fox), paid);
        s.target_object(if paid { fox } else { another })
            .pass_all()
            .pass_all();
        assert!(!s.st.still_there(vase));
        assert_eq!(s.st.still_there(fox), !paid);
        assert_eq!(
            s.count(|e| matches!(e, Event::AdditionalCostChosen { .. })),
            usize::from(paid)
        );
    }
}
#[test]
fn an_inexpensive_ordinary_path_is_playable_without_kicker() {
    let mut sc = setup(CURRENT, 1);
    let vase = sc.card(B, Battlefield, VASE);
    sc.card(B, Battlefield, FOX);
    let mut s = Script::new(sc.build());
    s.cast(SPELL);
    assert_eq!(
        s.options(),
        [OptionDesc::Target {
            target: Target::Object(vase)
        }]
    );
    s.target_object(vase).pay().pass_all();
    assert!(s.find(B, Exile, VASE).is_some());
}
#[test]
fn kicked_phasing_targets_only_the_player() {
    let mut sc = setup(HIDE, 3);
    sc.life(A, 2);
    let own = sc.card(A, Battlefield, FOX);
    let fox = sc.card(B, Battlefield, FOX);
    let thorn = sc.card(B, Battlefield, THORN);
    let mut s = Script::new(sc.build());
    s.cast(SPELL);
    kick(&mut s, true);
    assert!(!has(&s, fox));
    s.target_player(B).pay().pass_all();
    assert_eq!(s.st.player(A).life, 2);
    assert!(s.st.still_there(own));
    for id in [fox, thorn] {
        assert_eq!(s.st.object(id).zone, PhasedOut);
    }
}
#[test]
fn variable_kicker_can_target_zero_or_many() {
    for n in [0, 2] {
        let mut sc = setup(SHELTER, 3);
        let cats: Vec<_> = (0..n).map(|_| sc.card(A, Battlefield, FOX)).collect();
        let mut s = Script::new(sc.build());
        s.cast(SPELL);
        assert_eq!(s.options().contains(&OptionDesc::Decline), n > 0);
        kick(&mut s, true);
        if n > 0 {
            assert_eq!(s.decision().prim, Primitive::PickN { min: 0, max: n });
            s.respond(Response::Pick(vec![0, 1]));
        }
        s.pay().pass_all();
        assert!(s.st.stack.is_empty());
        for c in cats {
            assert!(chars(&s.st, c).has(Indestructible));
        }
    }
}
#[test]
fn mismatched_counts_conditions_or_unrelated_maxima_stay_blocked() {
    for bad in [
        CURRENT.replace("TargetMax$ Large", "TargetMax$ Small"),
        CURRENT.replace("K:Kicker:2", "K:Kicker:2\nK:Kicker:3"),
        CURRENT.replace("Condition$ Kicked", "Condition$ UnknownBranch"),
        CURRENT.replace("Count$Kicked.1.0", "Count$Kicked.2.0"),
        SHELTER.replace(
            "Count$Valid Creature.YouCtrl",
            "Count$Valid Artifact.YouCtrl",
        ),
    ] {
        assert!(!forge_test_blockers(&bad).is_empty(), "{bad}");
    }
}
