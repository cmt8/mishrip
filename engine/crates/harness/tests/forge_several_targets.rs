//! One instruction with several targets (D-113 part 3): "return two target creature cards
//! from your graveyard to the battlefield tapped", "up to two target creatures can't block
//! this turn". Invented cards in Forge's format. Rules text:
//! docs/rules-notes/d113-several-targets.md (CR 115.3, 608.2b, 608.2c, 401.4).

use engine_core::testing::Scenario;
use engine_core::turn::Step;
use engine_core::zones::Zone;
use engine_core::{
    ChoiceKind, GameConfig, ObjectId, OptionDesc, PlayerId, Primitive, Response, player_view,
};
use harness::script::Script;
use harness::{forge_test_blockers, forge_test_catalog};

const P0: PlayerId = PlayerId(0);
const P1: PlayerId = PlayerId(1);

const OFFERING: &str = "Name:Test Grim Offering\nManaCost:2 B\nTypes:Sorcery\n\
    A:SP$ Sacrifice | Defined$ You | SacValid$ Creature | RememberSacrificed$ True | SubAbility$ Rise | SpellDescription$ Text.\n\
    SVar:Rise:DB$ ChangeZone | ValidTgts$ Creature.YouCtrl | TargetMin$ 2 | TargetMax$ 2 | Origin$ Graveyard | Destination$ Battlefield | ConditionCheckSVar$ X | ConditionSVarCompare$ EQ1 | ConditionDescription$ If you do, | Tapped$ True | SubAbility$ DBCleanup\n\
    SVar:DBCleanup:DB$ Cleanup | ClearRemembered$ True\n\
    SVar:X:Remembered$Amount\n\
    Oracle:Choose two target creature cards in your graveyard. Sacrifice a creature. If you do, return the chosen cards to the battlefield tapped.";

const SCOUR: &str = "Name:Test Grave Scour\nManaCost:B\nTypes:Instant\n\
    A:SP$ ChangeZone | ValidTgts$ Creature.YouCtrl | Origin$ Graveyard | Destination$ Exile | TgtPrompt$ Text | SpellDescription$ Text.\n\
    Oracle:Exile target creature card from your graveyard.";

const PANIC: &str = "Name:Test Panic Shout\nManaCost:2 R\nTypes:Sorcery\n\
    A:SP$ Pump | ValidTgts$ Creature | TargetMin$ 0 | TargetMax$ 2 | KW$ HIDDEN CARDNAME can't block. | IsCurse$ True | SpellDescription$ Up to two target creatures can't block this turn.\n\
    Oracle:Up to two target creatures can't block this turn.";

fn bear(name: &str) -> String {
    format!("Name:{name}\nManaCost:1 G\nTypes:Creature Bear\nPT:2/2\nOracle:")
}

fn scenario(cards: &[String], seed: u64) -> Scenario {
    let refs: Vec<&str> = cards.iter().map(String::as_str).collect();
    let mut sc = Scenario::new(
        GameConfig::commander(2),
        forge_test_catalog(&refs, &[]),
        seed,
    );
    for p in [P0, P1] {
        sc.library(p, "Forest", 20);
    }
    sc.turn(P0, Step::PrecombatMain);
    sc
}

/// Pass priority, and answer anything else with the least it allows (the first options),
/// until `done`.
fn drive_until(s: &mut Script, done: impl Fn(&Script) -> bool) {
    for _ in 0..5_000 {
        if s.next.is_none() || done(s) {
            return;
        }
        if s.kind() == ChoiceKind::Priority {
            s.pass();
            continue;
        }
        let r = match &s.decision().prim {
            Primitive::PickN { min, .. } => Response::Pick((0..(*min).max(1)).collect()),
            Primitive::PickNumber { min, .. } => Response::Number(*min),
            Primitive::Allocate { per_min, .. } => Response::Allocate(per_min.clone()),
            Primitive::Order => Response::Order((0..s.options().len()).collect()),
        };
        s.respond(r);
    }
    panic!("never got there");
}

fn settle(s: &mut Script) {
    s.pass();
    drive_until(s, |s| {
        s.kind() == ChoiceKind::Priority && s.who() == P0 && s.st.stack.is_empty()
    });
}

fn on_battlefield(s: &Script, name: &str) -> Vec<ObjectId> {
    s.st.zones
        .battlefield
        .iter()
        .copied()
        .filter(|&id| s.name(id) == name)
        .collect()
}

fn cards() -> Vec<String> {
    vec![
        OFFERING.to_string(),
        SCOUR.to_string(),
        bear("Test Grave Bear"),
        bear("Test Grave Wolf"),
        bear("Test Fodder"),
    ]
}

// CR 608.2c, 115.3: "Sacrifice a creature. If you do, return the chosen cards to the
// battlefield tapped" — both targets return, tapped. With no creature to sacrifice, none does.
#[test]
fn cr_608_2c_if_you_do_return_both() {
    for fodder in [true, false] {
        let mut sc = scenario(&cards(), 1);
        sc.cards(P0, Zone::Battlefield, &["Swamp", "Swamp", "Swamp"]);
        if fodder {
            sc.card(P0, Zone::Battlefield, "Test Fodder");
        }
        sc.cards(P0, Zone::Graveyard, &["Test Grave Bear", "Test Grave Wolf"]);
        sc.card(P0, Zone::Hand, "Test Grim Offering");
        let mut s = Script::new(sc.build());
        s.cast("Test Grim Offering")
            .target("Test Grave Bear")
            .target("Test Grave Wolf")
            .pay();
        settle(&mut s);
        let back: Vec<ObjectId> = ["Test Grave Bear", "Test Grave Wolf"]
            .iter()
            .flat_map(|n| on_battlefield(&s, n))
            .collect();
        if fodder {
            assert_eq!(back.len(), 2, "both return");
            assert!(back.iter().all(|&id| s.st.object(id).tapped), "tapped");
            assert!(on_battlefield(&s, "Test Fodder").is_empty(), "sacrificed");
        } else {
            assert!(back.is_empty(), "nothing sacrificed, nothing returns");
        }
    }
    let cat = forge_test_catalog(&[OFFERING], &[]);
    let text = card_model::describe::rules_text(cat.get(cat.find("Test Grim Offering").unwrap()));
    assert!(
        text[0].contains("each of two target creature cards"),
        "{text:?}"
    );
}

// CR 608.2b: each target is judged on its own as the spell resolves — one exiled in response
// is illegal and stays exiled; the other still returns.
#[test]
fn cr_608_2b_each_target_is_judged_on_its_own() {
    let mut sc = scenario(&cards(), 2);
    sc.cards(P0, Zone::Battlefield, &["Swamp", "Swamp", "Swamp", "Swamp"]);
    sc.card(P0, Zone::Battlefield, "Test Fodder");
    sc.cards(P0, Zone::Graveyard, &["Test Grave Bear", "Test Grave Wolf"]);
    sc.cards(P0, Zone::Hand, &["Test Grim Offering", "Test Grave Scour"]);
    let mut s = Script::new(sc.build());
    s.cast("Test Grim Offering")
        .target("Test Grave Bear")
        .target("Test Grave Wolf")
        .pay();
    let bear = s.find(P0, Zone::Graveyard, "Test Grave Bear").unwrap();
    s.cast("Test Grave Scour").target_object(bear).pay();
    settle(&mut s);
    assert!(on_battlefield(&s, "Test Grave Bear").is_empty());
    assert!(s.find(P0, Zone::Exile, "Test Grave Bear").is_some());
    assert_eq!(on_battlefield(&s, "Test Grave Wolf").len(), 1);
}

/// The attackers `blocker` may block, as the declaration previews it.
fn block_options(s: &Script, blocker: ObjectId) -> Vec<ObjectId> {
    let v = player_view(&s.st, s.who());
    v.declaration
        .iter()
        .find(|a| a.creature == blocker)
        .map(|a| {
            a.options
                .iter()
                .filter_map(|o| match o {
                    OptionDesc::Block { attacker, .. } => Some(*attacker),
                    _ => None,
                })
                .collect()
        })
        .unwrap_or_default()
}

// CR 611.2, 613.11, 608.2b: "up to two target creatures can't block this turn" — each target
// is under the rule for the turn; another creature isn't.
#[test]
fn cr_611_2_up_to_two_target_creatures_cant_block() {
    let all = [
        PANIC.to_string(),
        bear("Test Grave Bear"),
        bear("Test Grave Wolf"),
        bear("Test Fodder"),
    ];
    let mut sc = scenario(&all, 3);
    sc.cards(P0, Zone::Battlefield, &["Mountain", "Mountain", "Mountain"]);
    let attacker = sc.card(P0, Zone::Battlefield, "Test Fodder");
    let a = sc.card(P1, Zone::Battlefield, "Test Grave Bear");
    let b = sc.card(P1, Zone::Battlefield, "Test Grave Wolf");
    let c = sc.card(P1, Zone::Battlefield, "Test Fodder");
    sc.card(P0, Zone::Hand, "Test Panic Shout");
    let mut s = Script::new(sc.build());
    s.cast("Test Panic Shout")
        .target_object(a)
        .target_object(b)
        .pay();
    settle(&mut s);
    drive_until(&mut s, |s| s.kind() == ChoiceKind::DeclareAttackers);
    while s.kind() == ChoiceKind::DeclareAttackers {
        let i = s.options().iter().position(|o| {
            matches!(o, OptionDesc::Attack { attacker: x, defender } if *x == attacker && *defender == P1)
        });
        s.respond(Response::Pick(i.into_iter().collect()));
    }
    drive_until(&mut s, |s| s.kind() == ChoiceKind::DeclareBlockers);
    assert!(block_options(&s, a).is_empty() && block_options(&s, b).is_empty());
    assert_eq!(block_options(&s, c), [attacker], "the third may block");
}

// D-1033, CR 401.4. A public group goes on top in the order its owner chooses.
#[test]
fn the_owner_privately_arranges_both_target_lands() {
    let plow = "Name:Test Plow\nManaCost:3 G G\nTypes:Sorcery\n\
        A:SP$ ChangeZone | ValidTgts$ Land | TargetMin$ 2 | TargetMax$ 2 | Origin$ Battlefield | Destination$ Library | LibraryPosition$ 0 | SpellDescription$ Text.\n\
        Oracle:Put two target lands on top of their owners' libraries.";
    let mut sc = scenario(&[plow.to_owned()], 1033);
    sc.card(P0, Zone::Hand, "Test Plow");
    sc.cards(P0, Zone::Battlefield, &["Forest"; 5]);
    let lands = sc.cards(P1, Zone::Battlefield, &["Mountain", "Island"]);
    let mut s = Script::new(sc.build());
    s.cast("Test Plow")
        .target_object(lands[0])
        .target_object(lands[1])
        .pay()
        .pass_all();
    assert_eq!((s.kind(), s.who()), (ChoiceKind::OrderAtDepth, P1));
    assert!(player_view(&s.st, P0).decision.is_none());
    s.respond(Response::Order(vec![1, 0]));
    let library = &s.st.zones.libraries[P1.index()];
    assert_eq!(
        &library[20..],
        &["Mountain", "Island"].map(|name| s.find(P1, Zone::Library, name).unwrap())
    );
    let caster_orders = plow.replace("LibraryPosition$ 0", "LibraryPosition$ 0 | Chooser$ You");
    assert!(!forge_test_blockers(&caster_orders).is_empty());
}
