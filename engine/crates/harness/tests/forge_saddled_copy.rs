//! D-2153. See docs/rules-notes/d2153-saddled-copy.md.
use card_model::{CounterKind, describe::rules_text};
use engine_core::{
    ChoiceKind, GameConfig, ObjectId, OptionDesc, PlayerId, Response, testing::Scenario,
    turn::Step, zones::Zone::*,
};
use harness::{forge_test_blockers, forge_test_catalog, load_json, save_json, script::Script};
const A: PlayerId = PlayerId(0);
const B: PlayerId = PlayerId(1);
const C: PlayerId = PlayerId(2);
const NAME: &str = "Test Fog Mount";
const MOUNT: &str = "Name:Test Fog Mount\nManaCost:3\nTypes:Creature Elk Mount\nPT:3/4\nK:Saddle:1\n\
 T:Mode$ Attacks | ValidCard$ Card.Self+IsSaddled | TriggerZones$ Battlefield | Execute$ Rider | TriggerDescription$ Text.\n\
 SVar:Rider:DB$ CopyPermanent | Choices$ Creature.nonLegendary+SaddledThisTurn | TokenTapped$ True | TokenAttacking$ True | AtEOT$ Sacrifice | SubAbility$ Again\n\
 SVar:Again:DB$ CopyPermanent | Choices$ Creature.nonLegendary+SaddledThisTurn | TokenTapped$ True | TokenAttacking$ True | AtEOT$ Sacrifice\nOracle:Text.";
const DOUBLE: &str = "Name:Test Twin Fog\nManaCost:0\nTypes:Enchantment\n\
R:Event$ CreateToken | ValidToken$ Card.YouCtrl | ActiveZones$ Battlefield | ReplaceWith$ More | Description$ Text.\nSVar:More:DB$ ReplaceToken | Type$ Amount\nOracle:Text.";
const OTHER: &str =
    "Name:Test Stone Cart\nManaCost:1\nTypes:Creature Elk Mount\nPT:1/4\nK:Saddle:1\nOracle:Text.";
const FOX: &str =
    "Name:Test Fog Fox\nManaCost:1\nTypes:Creature Fox\nPT:1/1\nK:Shroud\nOracle:Text.";
const BEAR: &str = "Name:Test Fog Bear\nManaCost:1\nTypes:Creature Bear\nPT:2/2\n\
 T:Mode$ Attacks | ValidCard$ Card.Self | TriggerZones$ Battlefield | Execute$ Harm | TriggerDescription$ Text.\nSVar:Harm:DB$ Draw | NumCards$ 1\nOracle:Text.";
const HERO: &str = "Name:Test Fog Hero\nManaCost:1\nTypes:Legendary Creature Hero\nPT:1/2\nOracle:";
const BOUNCE: &str = "Name:Test Fog Retreat\nManaCost:0\nTypes:Instant\nA:SP$ ChangeZone | ValidTgts$ Creature | Origin$ Battlefield | Destination$ Hand | SpellDescription$ Text.\nOracle:Text.";
const TAKE: &str = "Name:Test Fog Capture\nManaCost:0\nTypes:Instant\nA:SP$ GainControl | ValidTgts$ Creature | SpellDescription$ Text.\nOracle:Text.";
fn scene() -> (Script, ObjectId, ObjectId, ObjectId, ObjectId, ObjectId) {
    let mut sc = Scenario::new(
        GameConfig::commander(3),
        forge_test_catalog(&[MOUNT, OTHER, FOX, BEAR, HERO, BOUNCE, TAKE, DOUBLE], &[]),
        2153,
    );
    sc.turn(A, Step::PrecombatMain);
    for p in [A, B, C] {
        sc.library(p, "Forest", 7);
    }
    let mount = sc.card(A, Battlefield, NAME);
    sc.card(A, Battlefield, "Test Stone Cart");
    let fox = sc.card(A, Battlefield, "Test Fog Fox");
    sc.counters(fox, CounterKind::PlusOne, 2);
    let bear = sc.card(A, Battlefield, "Test Fog Bear");
    let other = sc.card(A, Battlefield, "Test Fog Bear");
    let hero = sc.card(A, Battlefield, "Test Fog Hero");
    sc.cards(A, Hand, &["Test Fog Retreat", "Test Twin Fog"]);
    sc.card(B, Hand, "Test Fog Capture");
    let text = rules_text(sc.st.card_def(mount)).join(" ");
    assert!(
        text.contains("saddled")
            && text.contains("nonlegendary creature that saddled")
            && text.contains("attacking")
            && text.contains("next end step"),
        "{text}"
    );
    (Script::new(sc.build()), mount, fox, bear, other, hero)
}
fn ride(s: &mut Script, source: &str, rider: ObjectId) {
    s.activate(source)
        .pick("ride", |_, o| *o == OptionDesc::Card { card: rider });
    if s.options().contains(&OptionDesc::Decline) {
        s.pick("done", |_, o| *o == OptionDesc::Decline);
    }
    s.pass_all();
}
fn attack(s: &mut Script, mount: ObjectId) {
    s.pass_all().pass_all().pick("attack", |_, o| {
        *o == OptionDesc::Attack {
            attacker: mount,
            defender: B,
        }
    });
    while s.kind() == ChoiceKind::DeclareAttackers {
        s.respond(Response::Pick(Vec::new()));
    }
}
fn defend(s: &mut Script, p: PlayerId) {
    assert!(matches!(s.kind(), ChoiceKind::ChooseDefender { .. }));
    s.pick(
        "defender",
        |_, o| matches!(o,OptionDesc::Attack{defender,..}if *defender==p),
    );
}
fn copies(s: &Script) -> Vec<ObjectId> {
    s.st.zones
        .battlefield
        .iter()
        .copied()
        .filter(|&id| s.st.object(id).is_token)
        .collect()
}
#[test]
fn cr_608_2c_independent_models_defenders_and_delayed_sacrifices() {
    for same in [false, true] {
        let (mut s, mount, fox, bear, other, hero) = scene();
        ride(&mut s, NAME, fox);
        ride(&mut s, NAME, bear);
        ride(&mut s, NAME, hero);
        ride(&mut s, "Test Stone Cart", other);
        attack(&mut s, mount);
        assert_eq!(s.st.stack.len(), 1);
        s.pass_all();
        assert_eq!(s.kind(), ChoiceKind::ChooseCards);
        assert_eq!(s.options().len(), 2);
        s.pick("shrouded", |_, o| *o == OptionDesc::Card { card: fox });
        defend(&mut s, C);
        assert_eq!(s.kind(), ChoiceKind::ChooseCards);
        assert_eq!(s.options().len(), 2);
        let mut t = Script::new(load_json(&save_json(&s.st)).unwrap());
        for g in [&mut s, &mut t] {
            let model = if same { fox } else { bear };
            g.pick("again", |_, o| *o == OptionDesc::Card { card: model });
            defend(g, B);
            assert!(g.st.stack.is_empty());
            let attacks = &g.st.combat.as_ref().unwrap().attackers;
            assert_eq!(attacks.len(), 3);
            assert_eq!(g.st.delayed.len(), 2);
            for (i, (rider, defender)) in [(fox, C), (model, B)].into_iter().enumerate() {
                let id = attacks[i + 1].attacker;
                assert_eq!(attacks[i + 1].defender, defender);
                assert_eq!(g.name(id), g.name(rider));
                let o = g.st.object(id);
                assert!(o.is_token && o.tapped && o.counters.is_empty());
                assert_eq!(g.st.delayed[i].objects, [id]);
            }
            for _ in 0..20 {
                match g.kind() {
                    ChoiceKind::Priority if g.st.stack.is_empty() => g.pass_all(),
                    ChoiceKind::DeclareBlockers => g.respond(Response::Pick(vec![])),
                    ChoiceKind::OrderTriggers => {
                        g.respond(Response::Order((0..g.options().len()).collect()))
                    }
                    _ => break,
                };
            }
            assert_eq!(g.st.stack.len(), 2);
            g.pass_all();
            assert_eq!(copies(g).len(), 1);
            g.pass_all();
            assert!(copies(g).is_empty());
        }
        assert_eq!(s.st.state_hash(), t.st.state_hash());
    }
}
#[test]
fn cr_113_7a_removing_mount_does_not_erase_riders_but_removing_the_last_rider_does() {
    for rider_leaves in [false, true] {
        let (mut s, mount, _, bear, _, _) = scene();
        ride(&mut s, NAME, bear);
        attack(&mut s, mount);
        s.cast("Test Fog Retreat")
            .target_object(if rider_leaves { bear } else { mount })
            .pass_all()
            .pass_all();
        if !rider_leaves {
            defend(&mut s, B);
            defend(&mut s, B);
        }
        assert_eq!(copies(&s).len(), if rider_leaves { 0 } else { 2 });
    }
}
#[test]
fn cr_614_6_each_delay_takes_all_tokens_from_its_own_creation() {
    let (mut s, mount, fox, ..) = scene();
    s.cast("Test Twin Fog").pass_all();
    ride(&mut s, NAME, fox);
    attack(&mut s, mount);
    s.pass_all();
    for player in [B, C, C, B] {
        defend(&mut s, player);
    }
    let tokens = copies(&s);
    assert_eq!(tokens.len(), 4);
    assert_eq!(s.st.delayed.len(), 2);
    for (i, d) in s.st.delayed.iter().enumerate() {
        assert_eq!(d.objects, tokens[i * 2..i * 2 + 2]);
    }
}
#[test]
fn a_stolen_rider_is_still_eligible() {
    let (mut s, mount, _, bear, _, _) = scene();
    ride(&mut s, NAME, bear);
    attack(&mut s, mount);
    s.pass()
        .cast("Test Fog Capture")
        .target_object(bear)
        .pass_all()
        .pass_all();
    defend(&mut s, B);
    defend(&mut s, C);
    assert_eq!(copies(&s).len(), 2);
    for id in copies(&s) {
        assert_eq!(s.st.object(id).owner, A);
    }
}
#[test]
fn require_an_attacking_saddled_mount_and_matching_choice() {
    let (mut s, mount, ..) = scene();
    attack(&mut s, mount);
    assert!(s.st.stack.is_empty());
    for bad in [
        MOUNT.replace("nonLegendary", "Legendary"),
        MOUNT.replace("SaddledThisTurn", "SaddledLastTurn"),
        MOUNT.replace(
            "DB$ CopyPermanent | Choices",
            "DB$ CopyPermanent | ValidTgts$ Creature | Choices",
        ),
    ] {
        assert!(!forge_test_blockers(&bad).is_empty(), "{bad}");
    }
}
