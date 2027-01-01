//! D-521. See docs/rules-notes/d521-activation-reductions.md.
use engine_core::client::Seat;
use engine_core::stack::Target;
use engine_core::testing::Scenario;
use engine_core::turn::Step;
use engine_core::zones::Zone::{Battlefield, Hand};
use engine_core::{GameConfig, ObjectId, OptionDesc, PlayerId, seat_view};
use harness::{forge_test_blockers, forge_test_catalog, load_json, save_json, script::Script};

const A: PlayerId = PlayerId(0);
const B: PlayerId = PlayerId(1);
const TOOL: &str = "Name:Test Fob\nManaCost:0\nTypes:Artifact Equipment\nK:Equip:4:::ReduceCost$ X:Text.\nSVar:X:Targeted$CardNumColors\nOracle:Text.";
const CAT: &str = "Name:Test Cat\nManaCost:U W U\nTypes:Creature Cat\nPT:2/2\nOracle:";
const CUB: &str = "Name:Test Cub\nManaCost:U\nTypes:Creature Cat\nPT:1/1\nOracle:";
const COPY: &str = "Name:Test Smith\nManaCost:1\nTypes:Creature Human\nPT:2/2\n\
T:Mode$ ChangesZone | Origin$ Any | Destination$ Battlefield | ValidCard$ Equipment.YouCtrl+!token+Other | TriggerZones$ Battlefield | Execute$ Echo | TriggerDescription$ Text.\n\
SVar:Echo:DB$ CopyPermanent | Defined$ TriggeredCardLKICopy | AddStaticAbilities$ Cut | AtEOT$ SacrificeUpkeep\n\
SVar:Cut:Mode$ ReduceCost | ValidCard$ Card.Self | ValidSpell$ Activated.Equip | Amount$ 2 | Description$ Text.\nOracle:Text.";
const RUNNER: &str = "Name:Test Bouncer\nManaCost:U\nTypes:Creature Ninja\nPT:1/1\n\
S:Mode$ ReduceCost | ValidCard$ Card | ValidSpell$ Activated.Ninjutsu | Activator$ You | Amount$ 1 | Description$ Text.\nOracle:Text.";
const SPY: &str = "Name:Test Prowler\nManaCost:U\nTypes:Creature Ninja\nPT:3/1\nK:Ninjutsu:1 U\nOracle:Ninjutsu {1}{U}";

fn scene(mana: usize) -> Scenario {
    let mut sc = Scenario::new(
        GameConfig::constructed_1v1(),
        forge_test_catalog(&[TOOL, CAT, CUB, COPY, RUNNER, SPY], &[]),
        521,
    );
    for p in [A, B] {
        sc.library(p, "Forest", 8);
    }
    sc.cards(A, Battlefield, &vec!["Island"; mana]);
    sc.turn(A, Step::PrecombatMain);
    sc
}
fn can(s: &Script, id: ObjectId) -> bool {
    s.has(|_, o| matches!(o,OptionDesc::ActivateAbility{source,..} if *source==id))
}

#[test]
fn cr_602_2b_legal_target_colors_set_the_discount() {
    for n in 1..=3 {
        let mut sc = scene(n);
        let fob = sc.card(A, Battlefield, "Test Fob");
        let cat = sc.card(A, Battlefield, "Test Cat");
        let cub = sc.card(A, Battlefield, "Test Cub");
        let mut s = Script::new(sc.build());
        assert_eq!(can(&s, fob), n >= 2);
        if n == 1 {
            continue;
        }
        s.activate("Test Fob");
        assert!(s.has(|_, o| matches!(o,OptionDesc::Target{target:Target::Object(t)}if *t==cat)));
        assert_eq!(
            s.has(|_, o| matches!(o,OptionDesc::Target{target:Target::Object(t)}if *t==cub)),
            n == 3
        );
        let mut s = Script::new(load_json(&save_json(&s.st)).unwrap());
        let target = if n == 2 { cat } else { cub };
        s.target_object(target).pay().pass_all();
        assert_eq!(s.st.object(fob).attached_to, Some(target));
        assert!(
            s.st.zones
                .battlefield
                .iter()
                .all(|&id| s.name(id) != "Island" || s.st.object(id).tapped)
        );
    }
}

#[test]
fn cr_707_9a_only_the_copy_has_the_extra_reduction() {
    let mut sc = scene(1);
    sc.card(A, Battlefield, "Test Smith");
    let cub = sc.card(A, Battlefield, "Test Cub");
    sc.card(A, Hand, "Test Fob");
    let mut s = Script::new(sc.build());
    s.cast("Test Fob").pay().pass_all().pass_all();
    let ids: Vec<_> =
        s.st.zones
            .battlefield
            .iter()
            .copied()
            .filter(|&x| s.name(x) == "Test Fob")
            .collect();
    assert_eq!(ids.len(), 2);
    assert!(!can(&s, ids[0]));
    assert!(can(&s, ids[1]));
    s.activate("Test Fob").target_object(cub).pay().pass_all();
    assert_eq!(s.st.object(ids[1]).attached_to, Some(cub));
}

#[test]
fn cr_702_49_the_discount_is_locked_before_returning_its_source() {
    for n in 0..=1 {
        let mut sc = scene(n);
        sc.turn(A, Step::BeginningOfCombat);
        let runner = sc.card(A, Battlefield, "Test Bouncer");
        let spy = sc.card(A, Hand, "Test Prowler");
        let mut s = Script::new(sc.build());
        s.pass_all()
            .pick(
                "attack",
                |_, o| matches!(o,OptionDesc::Attack{defender,..} if *defender==B),
            )
            .pass_all();
        assert!(
            !seat_view(&s.st, Seat::Spectator)
                .revealed
                .iter()
                .any(|o| o.id == spy)
        );
        assert_eq!(can(&s, spy), n != 0);
        if n != 0 {
            s.activate("Test Prowler").pay();
            let mut s = Script::new(load_json(&save_json(&s.st)).unwrap());
            s.pick("return", |_, o| *o == OptionDesc::Card { card: runner })
                .pass_all();
            assert!(s.find(A, Hand, "Test Bouncer").is_some());
            assert!(s.find(A, Battlefield, "Test Prowler").is_some());
        }
    }
}

#[test]
fn cr_603_6a_a_nontoken_equipment_can_trigger_on_its_own_entry() {
    for other in [false, true] {
        let mut source = COPY
            .replace("Creature Human\nPT:2/2", "Artifact Equipment")
            .replace("ManaCost:1", "ManaCost:0");
        if !other {
            source = source.replace("+Other", "");
        }
        let mut sc = Scenario::new(
            GameConfig::constructed_1v1(),
            forge_test_catalog(&[&source], &[]),
            521,
        );
        for p in [A, B] {
            sc.library(p, "Forest", 8);
        }
        sc.turn(A, Step::PrecombatMain);
        sc.card(A, Hand, "Test Smith");
        let mut s = Script::new(sc.build());
        s.cast("Test Smith").pass_all();
        assert_eq!(s.st.stack.len(), usize::from(!other));
        if !other {
            s.pass_all();
            assert_eq!(s.st.zones.battlefield.len(), 2);
            assert!(s.st.stack.is_empty());
        }
    }
}

#[test]
fn unsupported_ability_restrictions_stay_blocked() {
    for text in [
        TOOL.replace("CardNumColors", "CardManaCost"),
        TOOL.replace("ReduceCost", "AlternateCost"),
        RUNNER.replace("Activator$ You", "Activator$ Opponent"),
        COPY.replace("Card.Self", "Card.Other"),
    ] {
        assert!(!forge_test_blockers(&text).is_empty(), "{text}");
    }
}
