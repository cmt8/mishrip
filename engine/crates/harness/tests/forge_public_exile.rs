//! D-1415. Public exile choices and an optional draw for a targeted opponent.
use card_model::{CounterKind as K, describe::rules_text};
use engine_core::{
    ChoiceKind, Event, GameConfig, OptionDesc, PlayerId, Primitive, Response, player_view,
    testing::Scenario, turn::Step, zones::Zone::*,
};
use harness::{forge_test_blockers, forge_test_catalog, load_json, save_json, script::Script};
const A: PlayerId = PlayerId(0);
const B: PlayerId = PlayerId(1);
const C: PlayerId = PlayerId(2);
const NAME: &str = "Test Winter Chronicle";
const SAGA: &str = r#"Name:Test Winter Chronicle
ManaCost:0
Types:Enchantment Saga
K:Chapter:3:Round,Offer,Shift
SVar:Round:DB$ RepeatEach | RepeatPlayers$ Player | StartingWith$ You | RepeatSubAbility$ Pick | SubAbility$ Away | SpellDescription$ Text.
SVar:Pick:DB$ ChooseCard | ChoiceTitle$ Choose one | MinAmount$ 0 | Amount$ 1 | Defined$ Remembered | Choices$ Permanent.cmcGE2+OppCtrl | RememberChosen$ True
SVar:Away:DB$ ChangeZone | Origin$ Battlefield | Destination$ Exile | Defined$ Remembered | SubAbility$ Done
SVar:Done:DB$ Cleanup | ClearChosenCard$ True | ClearRemembered$ True
SVar:Offer:DB$ Draw | Defined$ You | ValidTgts$ Opponent | NumCards$ 1 | UnlessCost$ Draw<2/Player.targetedBy> | UnlessPayer$ You | UnlessSwitched$ True | SpellDescription$ Text.
SVar:Shift:DB$ ChangeZone | Origin$ Battlefield | Destination$ Exile | RememberChanged$ True | SubAbility$ Back | SpellDescription$ Text.
SVar:Back:DB$ ChangeZone | Defined$ Remembered | Origin$ Exile | Destination$ Battlefield | Transformed$ True | GainControl$ True | SubAbility$ Clean
SVar:Clean:DB$ Cleanup | ClearRemembered$ True
AlternateMode:DoubleFaced
Oracle:Text.

ALTERNATE

Name:Test Pale Guardian
ManaCost:no cost
Types:Creature Fox
PT:2/3
T:Mode$ SpellCast | ValidCard$ Card.YouCtrl | ValidActivatingPlayer$ You | TriggerZones$ Battlefield | Execute$ Wind | ActivatorThisTurnCast$ EQ2 | TriggerDescription$ Text.
SVar:Wind:DB$ Airbend | ValidTgts$ Permanent.nonLand+Other | TargetMin$ 0 | TargetMax$ 1
Oracle:Text."#;
const BIRD: &str =
    "Name:Test Winter Bird\nManaCost:2\nTypes:Creature Bird\nPT:2/1\nK:Shroud\nOracle:Shroud";
const BOX: &str =
    "Name:Test Winter Box\nManaCost:4\nTypes:Artifact\nK:Indestructible\nOracle:Indestructible";
const LIMIT: &str = "Name:Test Winter Limit\nManaCost:1\nTypes:Enchantment\nS:Mode$ CantDraw | ValidPlayer$ Opponent | DrawLimit$ 1 | Description$ Text.\nOracle:Text.";
const MORE: &str = "Name:Test Winter Tome\nManaCost:2\nTypes:Enchantment\nR:Event$ Draw | ActiveZones$ Battlefield | ValidPlayer$ You | ReplaceWith$ More | Description$ Text.\nSVar:More:DB$ Draw | NumCards$ 2 | Defined$ You\nOracle:Text.";
const VEIL: &str = "Name:Test Winter Veil\nManaCost:0\nTypes:Enchantment\nK:Flash\nS:Mode$ Continuous | Affected$ You | AddKeyword$ Hexproof | Description$ Text.\nOracle:Text.";
fn scene() -> Scenario {
    assert_eq!(forge_test_blockers(SAGA), Vec::<String>::new());
    let mut sc = Scenario::new(
        GameConfig::commander(3),
        forge_test_catalog(&[SAGA, BIRD, BOX, LIMIT, MORE, VEIL], &[]),
        1415,
    );
    for p in [A, B, C] {
        sc.library(p, "Forest", 12);
    }
    sc.turn(A, Step::PrecombatMain);
    sc
}
#[test]
fn the_pool_is_public_and_stable_until_everyone_has_chosen() {
    for duplicate in [true, false] {
        let mut sc = scene();
        let saga = sc.card(A, Hand, NAME);
        let own = sc.card(A, Battlefield, "Test Winter Bird");
        let small = sc.card(B, Battlefield, "Test Winter Limit");
        let bird = sc.card(B, Battlefield, "Test Winter Bird");
        let bx = sc.card(C, Battlefield, "Test Winter Box");
        let mut s = Script::new(sc.build());
        let words = rules_text(s.st.card_def(saga)).join(" ");
        assert!(
            words.contains("mana value 2 or greater")
                && words.contains("have target opponent draw two cards. If you do, draw a card"),
            "{words}"
        );
        s.cast(NAME).pass_all().pass_all();
        let pool = [bird, bx].map(|card| OptionDesc::Card { card });
        assert_eq!(s.kind(), ChoiceKind::ChooseToExile);
        assert_eq!(s.who(), A);
        assert_eq!(s.options(), pool);
        assert_eq!(s.decision().prim, Primitive::PickN { min: 0, max: 1 });
        s.respond(Response::Pick(vec![0]));
        assert_eq!(s.who(), B);
        assert_eq!(s.options(), pool);
        assert_eq!(player_view(&s.st, B).public_choices, [(A, vec![bird])]);
        s.respond(Response::Pick(if duplicate { vec![0] } else { vec![] }));
        assert_eq!(s.who(), C);
        assert_eq!(s.options(), pool);
        assert!(s.st.objects.contains_key(&bird));
        let mut replay = Script::new(load_json(&save_json(&s.st)).unwrap());
        for s in [&mut s, &mut replay] {
            s.respond(Response::Pick(vec![1]));
            assert!(s.find(B, Exile, "Test Winter Bird").is_some());
            assert!(s.find(C, Exile, "Test Winter Box").is_some());
            assert!(s.st.objects.contains_key(&own) && s.st.objects.contains_key(&small));
        }
        assert_eq!(s.st.state_hash(), replay.st.state_hash());
    }
}
fn next_chapter(mode: &str) -> Script {
    let mut sc = scene();
    sc.turn(A, Step::Draw);
    let card = sc.card(A, Battlefield, NAME);
    sc.counters(card, K::LORE, 1);
    match mode {
        "limit" => {
            sc.card(A, Battlefield, "Test Winter Limit");
        }
        "extra" => {
            sc.card(B, Battlefield, "Test Winter Tome");
        }
        "illegal" => {
            sc.card(B, Hand, "Test Winter Veil");
        }
        _ => {}
    }
    let mut s = Script::new(sc.build());
    s.pass_all().target_player(B);
    if mode == "illegal" {
        s.pass().cast("Test Winter Veil").pass_all();
    }
    s.events.clear();
    s.pass_all();
    s
}
#[test]
fn the_controller_decides_and_the_target_draws_first_even_if_replaced() {
    for mode in ["accept", "decline", "extra", "limit", "illegal"] {
        let mut s = next_chapter(mode);
        if !matches!(mode, "limit" | "illegal") {
            assert_eq!(s.who(), A);
            let option = if mode == "decline" {
                OptionDesc::Decline
            } else {
                OptionDesc::Accept
            };
            s.pick("offer", |_, o| *o == option);
        }
        assert_eq!(s.kind(), ChoiceKind::Priority, "{mode}");
        let draws: Vec<_> = s
            .events
            .iter()
            .filter_map(|e| {
                if let Event::Drew { player, .. } = e {
                    Some(*player)
                } else {
                    None
                }
            })
            .collect();
        let expected = match mode {
            "accept" => vec![B, B, A],
            "extra" => vec![B, B, B, B, A],
            _ => vec![],
        };
        assert_eq!(draws, expected, "{mode}");
    }
}
#[test]
fn no_qualifying_permanents_means_no_choices() {
    let mut sc = scene();
    sc.card(A, Hand, NAME);
    sc.card(A, Battlefield, "Test Winter Bird");
    let mut s = Script::new(sc.build());
    s.cast(NAME).pass_all().pass_all();
    assert_eq!(s.kind(), ChoiceKind::Priority);
    assert!(s.st.stack.is_empty());
}
#[test]
fn other_pools_payment_and_counts_are_rejected() {
    for (old, new) in [
        ("cmcGE2", "cmcLE2"),
        ("+OppCtrl", "+YouCtrl"),
        ("MinAmount$ 0", "MinAmount$ 1"),
        ("StartingWith$ You", "StartingWith$ Player"),
        ("Player.targetedBy", "Player.Opponent"),
        ("UnlessPayer$ You", "UnlessPayer$ Targeted"),
        ("Draw<2", "Draw<X"),
    ] {
        assert!(
            !forge_test_blockers(&SAGA.replace(old, new)).is_empty(),
            "{new}"
        );
    }
}
#[test]
fn turn_order_begins_with_the_trigger_controller_even_on_someone_elses_turn() {
    let guest = "Name:Test Winter Guest\nManaCost:0\nTypes:Creature Human\nPT:1/2\nK:Flash\n\
    T:Mode$ ChangesZone | Origin$ Any | Destination$ Battlefield | ValidCard$ Card.Self | Execute$ Round | TriggerDescription$ Text.\n\
    SVar:Round:DB$ RepeatEach | RepeatPlayers$ Player | StartingWith$ You | RepeatSubAbility$ Pick | SubAbility$ Send\n\
    SVar:Pick:DB$ ChooseCard | MinAmount$ 0 | Amount$ 1 | Defined$ Remembered | Choices$ Permanent.cmcGE1+OppCtrl | RememberChosen$ True\n\
    SVar:Send:DB$ ChangeZone | Origin$ Battlefield | Destination$ Exile | Defined$ Remembered | SubAbility$ End\n\
    SVar:End:DB$ Cleanup | ClearRemembered$ True\nOracle:Text.";
    let mut sc = Scenario::new(
        GameConfig::commander(3),
        forge_test_catalog(&[guest, BIRD], &[]),
        1415,
    );
    for p in [A, B, C] {
        sc.library(p, "Forest", 6);
    }
    sc.turn(A, Step::PrecombatMain);
    sc.card(B, Hand, "Test Winter Guest");
    sc.card(B, Battlefield, "Test Winter Bird");
    let id = sc.card(A, Battlefield, "Test Winter Bird");
    let mut s = Script::new(sc.build());
    s.pass().cast("Test Winter Guest").pass_all().pass_all();
    for p in [B, C, A] {
        assert_eq!(s.who(), p);
        assert_eq!(s.options(), [OptionDesc::Card { card: id }]);
        s.respond(Response::Pick(vec![]));
    }
    assert!(s.st.objects.contains_key(&id));
}
