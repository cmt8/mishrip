//! D-1825. Separate the results of a mill from the subsequent moves to hand.
use card_model::{CounterKind, describe::rules_text};
use engine_core::{
    ChoiceKind, GameConfig, OptionDesc, PlayerId, Primitive, Response, player_view,
    testing::Scenario,
    turn::Step,
    zones::Zone::{Battlefield, Exile, Graveyard, Hand, Library},
};
use harness::{forge_test_blockers, forge_test_catalog, load_json, save_json, script::Script};
const A: PlayerId = PlayerId(0);
const B: PlayerId = PlayerId(1);
const FOX: &str = "Name:Test Creek Fox\nManaCost:3\nTypes:Creature Fox\nPT:1/2\nOracle:Text.";
const KEY: &str = "Name:Test Old Key\nManaCost:1\nTypes:Artifact\nOracle:Text.";
const TOWN: &str = "Name:Test Market\nManaCost:no cost\nTypes:Land Town\nOracle:Text.";
const TOKEN: &str = "Name:Test Coin\nManaCost:no cost\nTypes:Artifact\nOracle:Text.";
const ASH: &str = "Name:Test Dry Ash\nManaCost:1\nTypes:Enchantment\n\
 R:Event$ Moved | ActiveZones$ Battlefield | Destination$ Graveyard | ValidCard$ Card.!token+OppOwn | ReplaceWith$ Away | Description$ Text.\n\
 SVar:Away:DB$ ChangeZone | Hidden$ True | Origin$ All | Destination$ Exile | Defined$ ReplacedCard\nOracle:Text.";
const TRAIL: &str = "Name:Test Creek Trail\nManaCost:0\nTypes:Instant\n\
 A:SP$ Mill | NumCards$ 2 | RememberMilled$ True | SubAbility$ Take\n\
 SVar:Take:DB$ ChangeZone | Hidden$ True | Origin$ Graveyard,Exile | Destination$ Hand | ChangeType$ Permanent.IsRemembered | ChangeNum$ 1 | RememberChanged$ True | ForgetOtherRemembered$ True | SubAbility$ More\n\
 SVar:More:DB$ Token | TokenScript$ test_coin | TokenOwner$ You | ConditionCheckSVar$ Both | ConditionSVarCompare$ GT0 | SubAbility$ End\n\
 SVar:End:DB$ Cleanup | ClearRemembered$ True\n\
 SVar:Both:Count$Valid Fox.YouCtrl/Plus.Moved\nSVar:Moved:Remembered$Valid Fox\nOracle:Text.";
const SCOUT: &str = "Name:Test Market Scout\nManaCost:0\nTypes:Creature Cat\nPT:1/2\n\
 T:Mode$ ChangesZone | Origin$ Any | Destination$ Battlefield | ValidCard$ Card.Self | Execute$ Read | TriggerDescription$ Text.\n\
 SVar:Read:DB$ Mill | NumCards$ 2 | RememberMilled$ True | SubAbility$ Take\n\
 SVar:Take:DB$ ChangeZone | Hidden$ True | Origin$ Graveyard,Exile | Destination$ Hand | ChangeType$ Land.IsRemembered | RememberChanged$ True | ForgetOtherRemembered$ True | SubAbility$ More\n\
 SVar:More:DB$ GainLife | LifeAmount$ 3 | ConditionDefined$ Remembered | ConditionPresent$ Card.Town | SubAbility$ End\n\
 SVar:End:DB$ Cleanup | ClearRemembered$ True\nOracle:Text.";
const SEEK: &str = "Name:Test Woodland Seeker\nManaCost:0\nTypes:Creature Cat\nPT:3/3\n\
 T:Mode$ DamageDone | ValidSource$ Card.Self | ValidTarget$ Player | CombatDamage$ True | Execute$ Read | TriggerZones$ Battlefield | TriggerDescription$ Text.\n\
 SVar:Read:DB$ Mill | NumCards$ Hits | Defined$ You | RememberMilled$ True | SubAbility$ Take\n\
 SVar:Take:DB$ ChangeZone | Hidden$ True | Origin$ Graveyard,Exile | Destination$ Hand | ChangeType$ Land.IsRemembered,Artifact.IsRemembered | ChangeNum$ Hits | RememberChanged$ True | ForgetOtherRemembered$ True | SubAbility$ More\n\
 SVar:More:DB$ PutCounter | Defined$ Self | ConditionDefined$ Remembered | ConditionPresent$ Card | ConditionCompare$ EQ0 | CounterType$ P1P1 | CounterNum$ 1 | SubAbility$ End\n\
 SVar:End:DB$ Cleanup | ClearRemembered$ True\nSVar:Hits:TriggerCount$DamageAmount\nOracle:You may put any number of them into your hand.";
fn scene(library: &[&str]) -> Scenario {
    let mut sc = Scenario::new(
        GameConfig::commander(2),
        forge_test_catalog(
            &[FOX, KEY, TOWN, ASH, TRAIL, SCOUT, SEEK],
            &[("test_coin", TOKEN)],
        ),
        1825,
    );
    sc.turn(A, Step::PrecombatMain);
    sc.library(B, "Forest", 7);
    sc.cards(A, Library, library);
    sc
}
fn choose(s: &mut Script, name: &str) {
    if name.is_empty() {
        s.respond(Response::Pick(vec![]));
    } else {
        s.pick(
            "recover",
            |s, o| matches!(o,OptionDesc::Card{card} if s.name(*card)==name),
        );
    }
}
#[test]
fn control_or_recovery_can_each_qualify_but_never_twice() {
    for controls in [false, true] {
        for name in ["", "Test Old Key", "Test Creek Fox"] {
            for exile in [false, true] {
                let mut sc = scene(&["Test Creek Fox", "Test Old Key"]);
                sc.card(A, Hand, "Test Creek Trail");
                sc.card(B, Battlefield, "Test Creek Fox");
                for at in [Graveyard, Exile, Hand] {
                    sc.card(A, at, "Test Creek Fox");
                }
                if controls {
                    sc.card(A, Battlefield, "Test Creek Fox");
                }
                if exile {
                    sc.card(B, Battlefield, "Test Dry Ash");
                }
                let mut s = Script::new(sc.build());
                let text = rules_text(s.st.card_def(s.find(A, Hand, "Test Creek Trail").unwrap()))
                    .join(" ");
                assert!(
                    text.contains("or put a Fox card into your hand this way"),
                    "{text}"
                );
                s.cast("Test Creek Trail").pass_all().keep_graveyard_order();
                assert_eq!(s.kind(), ChoiceKind::ChooseCards);
                assert_eq!(s.decision().prim, Primitive::PickN { min: 0, max: 1 });
                assert_eq!(s.options().len(), 2);
                assert!(player_view(&s.st, B).decision.is_none());
                let mut replay = Script::new(load_json(&save_json(&s.st)).unwrap());
                for g in [&mut s, &mut replay] {
                    choose(g, name);
                    assert_eq!(g.st.zones.hands[0].len(), 1 + usize::from(!name.is_empty()));
                    assert_eq!(
                        g.st.zones
                            .battlefield
                            .iter()
                            .filter(|&&id| g.st.object(id).is_token)
                            .count(),
                        usize::from(controls || name == "Test Creek Fox")
                    );
                }
                assert_eq!(s.st.state_hash(), replay.st.state_hash());
            }
        }
    }
}
#[test]
fn a_milled_town_only_qualifies_if_put_in_hand() {
    for name in ["", "Forest", "Test Market"] {
        let mut sc = scene(&["Test Market", "Forest"]);
        sc.card(A, Hand, "Test Market Scout");
        sc.card(A, Battlefield, "Test Market");
        let mut s = Script::new(sc.build());
        s.cast("Test Market Scout")
            .pass_all()
            .pass_all()
            .keep_graveyard_order();
        choose(&mut s, name);
        assert_eq!(
            s.st.player(A).life,
            if name == "Test Market" { 43 } else { 40 }
        );
    }
}
#[test]
fn the_empty_result_includes_no_eligible_cards_and_declining_all() {
    for (hit, count) in [(false, 0), (true, 0), (true, 1), (true, 2)] {
        let mut sc = scene(if hit {
            &["Test Old Key", "Test Creek Fox", "Forest"]
        } else {
            &["Test Creek Fox"; 3]
        });
        sc.card(A, Battlefield, "Test Woodland Seeker");
        let mut s = Script::new(sc.build());
        let id = s.find(A, Battlefield, "Test Woodland Seeker").unwrap();
        let text = rules_text(s.st.card_def(id)).join(" ");
        assert!(
            text.contains("any number") && text.contains("no cards into your hand"),
            "{text}"
        );
        s.pass_all().pass_all();
        s.pick("attack", |_, o| {
            matches!(o, OptionDesc::Attack { defender: B, .. })
        });
        for _ in 0..20 {
            if s.kind() == ChoiceKind::ChooseCards || s.st.zones.graveyards[0].len() == 3 {
                break;
            }
            s.pass().keep_graveyard_order();
        }
        assert_eq!(s.st.player(B).life, 37);
        if hit {
            assert_eq!(s.decision().prim, Primitive::PickN { min: 0, max: 2 });
            s.respond(Response::Pick((0..count).collect()));
        }
        assert_eq!(s.st.zones.hands[0].len(), count);
        assert_eq!(
            s.st.object(id).counters_of(CounterKind::PlusOne),
            u32::from(count == 0)
        );
    }
}
#[test]
fn unrelated_memory_filters_sizes_and_destinations_stay_blocked() {
    for bad in [
        SEEK.replace("ChangeNum$ Hits", "ChangeNum$ 2"),
        SEEK.replace("any number", "one"),
        SEEK.replace("Artifact.IsRemembered", "Artifact"),
        SEEK.replace("RememberChanged$ True", "RememberChanged$ False"),
        SEEK.replace(
            "ForgetOtherRemembered$ True",
            "ForgetOtherRemembered$ False",
        ),
        SEEK.replace("ConditionCompare$ EQ0", "ConditionCompare$ GT0"),
        SEEK.replace("Destination$ Hand", "Destination$ Battlefield"),
        SCOUT.replace("ClearRemembered$ True", "ClearRemembered$ False"),
    ] {
        assert!(!forge_test_blockers(&bad).is_empty(), "{bad}");
    }
}
