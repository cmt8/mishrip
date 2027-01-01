//! D-2448. CR 107.1b, 111.2, 608.2e,h–i, 614.16, 704.4, 731.3c and 903.9a.
use card_model::CounterKind::PlusOne;
use engine_core::{
    ChoiceKind, Event, GameConfig, OptionDesc, PlayerId, layers::chars, testing::Scenario,
    turn::Step, zones::Zone::*,
};
use harness::{forge_test_catalog, load_json, save_json, script::Script};
const A: PlayerId = PlayerId(0);
const B: PlayerId = PlayerId(1);
const NAME: &str = "Trial Mirror Tide";
const TIDE:&str="Name:Trial Mirror Tide
ManaCost:0
Types:Sorcery
A:SP$ ChangeZoneAll | Origin$ Battlefield | Destination$ Exile | ChangeType$ Creature | SubAbility$ ByPlayer | RememberLKI$ True | SpellDescription$ Text.
SVar:ByPlayer:DB$ RepeatEach | RepeatPlayers$ Player | RepeatSubAbility$ Make | SubAbility$ Clear
SVar:Make:DB$ Token | TokenScript$ r_0_0_test_echo | TokenOwner$ Player.IsRemembered | ImprintTokens$ True | SubAbility$ Grow
SVar:Grow:DB$ PutCounter | Placer$ Player.IsRemembered | Defined$ Imprinted | CounterType$ P1P1 | CounterNum$ Weight | SubAbility$ End
SVar:End:DB$ Cleanup | ClearImprinted$ True
SVar:Clear:DB$ Cleanup | ClearRemembered$ True
SVar:Weight:RememberedLKI$Valid Card.RememberedPlayerCtrl$CardPower
Oracle:Exile all creatures.";
const TOKEN: (&str, &str) = (
    "r_0_0_test_echo",
    "Name:Trial Echo\nManaCost:no cost\nTypes:Creature Elemental\nPT:0/0\nOracle:Text.",
);
const CHIEF: &str =
    "Name:Trial Captain\nManaCost:3\nTypes:Legendary Creature Human\nPT:4/2\nOracle:Text.";
const BIRD: &str = "Name:Trial Hawk\nManaCost:2\nTypes:Creature Bird\nPT:2/3\nOracle:Text.";
const MOTH: &str =
    "Name:Trial Moth\nManaCost:3\nTypes:Creature Insect\nPT:3/3\nK:Mutate:1\nOracle:Text.";
const COLD: &str = "Name:Trial Frost\nManaCost:1\nTypes:Creature Wall\nPT:-2/3\nOracle:Text.";
const WALL: &str = "Name:Trial Stone\nManaCost:1\nTypes:Creature Wall\nPT:0/2\nOracle:Text.";
const DOUBLE: &str = "Name:Trial Mirror\nManaCost:2\nTypes:Enchantment\nR:Event$ CreateToken | ActiveZones$ Battlefield | ValidToken$ Card.YouCtrl | ReplaceWith$ Twice | Description$ Text.\nSVar:Twice:DB$ ReplaceToken | Type$ Amount\nR:Event$ AddCounter | ActiveZones$ Battlefield | ValidCard$ Permanent.YouCtrl+inZoneBattlefield | EffectOnly$ True | ReplaceWith$ Copy | Description$ Text.\nSVar:Copy:DB$ ReplaceCounter | ChooseCounter$ True | Amount$ N\nSVar:N:ReplaceCount$CounterNum/Twice\nOracle:Text.";

fn scene() -> Scenario {
    let mut sc = Scenario::new(
        GameConfig::commander(2),
        forge_test_catalog(&[TIDE, CHIEF, BIRD, COLD, WALL, MOTH, DOUBLE], &[TOKEN]),
        2448,
    );
    sc.turn(A, Step::PrecombatMain);
    for p in [A, B] {
        sc.library(p, "Forest", 8);
    }
    sc.card(A, Hand, NAME);
    sc
}
fn counts(s: &Script, p: PlayerId) -> Vec<u32> {
    s.st.zones
        .battlefield
        .iter()
        .copied()
        .filter_map(|id| {
            let o = s.st.object(id);
            (o.is_token && o.owner == p).then(|| o.counters_of(PlusOne))
        })
        .collect()
}

#[test]
fn a_stolen_commander_keeps_its_previous_controller_and_signed_power_for_the_sum() {
    let mut sc = scene();
    let chief = sc.commander(B, Battlefield, "Trial Captain");
    sc.st.objects.get_mut(&chief).unwrap().controller = A;
    sc.counters(chief, PlusOne, 1);
    sc.card(A, Battlefield, "Trial Frost");
    let token = sc.card(B, Battlefield, "Trial Hawk");
    sc.st.objects.get_mut(&token).unwrap().is_token = true;
    let mut s = Script::new(sc.build());
    s.cast(NAME).pass_all();
    assert_eq!((s.kind(), s.who()), (ChoiceKind::CommanderToCommandZone, B));
    assert!(s.find(B, Exile, "Trial Captain").is_some());
    assert_eq!(counts(&s, A), [3]);
    assert_eq!(counts(&s, B), [2]);
    let mut saved = Script::new(load_json(&save_json(&s.st)).unwrap());
    for g in [&mut s, &mut saved] {
        g.pick("to command", |_, o| *o == OptionDesc::Accept);
        assert!(g.find(B, Command, "Trial Captain").is_some());
        assert_eq!(counts(g, A), [3]);
        assert_eq!(counts(g, B), [2]);
    }
    assert_eq!(s.st.state_hash(), saved.st.state_hash());
}
#[test]
fn no_creatures_zero_and_negative_totals_still_create_the_tokens() {
    for creatures in [
        &[][..],
        &["Trial Stone"][..],
        &["Trial Frost"][..],
        &["Trial Frost", "Trial Hawk"][..],
    ] {
        let mut sc = scene();
        sc.cards(A, Battlefield, creatures);
        let mut s = Script::new(sc.build());
        s.cast(NAME).pass_all().keep_graveyard_order();
        assert_eq!(s.count(|e| matches!(e, Event::TokenCreated { .. })), 2);
        assert_eq!(s.count(|e| matches!(e, Event::CountersPut { .. })), 0);
        assert!(counts(&s, A).is_empty() && counts(&s, B).is_empty());
    }
}
#[test]
fn a_merged_permanent_contributes_once() {
    let mut sc = scene();
    let bird = sc.card(A, Battlefield, "Trial Hawk");
    sc.card(A, Battlefield, "Island");
    sc.card(A, Hand, "Trial Moth");
    let mut s = Script::new(sc.build());
    s.cast_with("Trial Moth")
        .target_object(bird)
        .pay()
        .pass_all();
    s.pick("above", |_, o| *o == OptionDesc::Mutate { above: true });
    assert_eq!(chars(&s.st, bird).power, Some(3));
    s.cast(NAME).pass_all();
    assert_eq!(
        s.kind(),
        ChoiceKind::OrderMeld {
            object: bird,
            zone: Exile
        }
    );
    let mut saved = Script::new(load_json(&save_json(&s.st)).unwrap());
    for g in [&mut s, &mut saved] {
        g.respond(engine_core::Response::Order(vec![1, 0]));
        assert!(g.find(A, Exile, "Trial Hawk").is_some());
        assert!(g.find(A, Exile, "Trial Moth").is_some());
        assert_eq!(counts(g, A), [3]);
    }
    assert_eq!(s.st.state_hash(), saved.st.state_hash());
}

#[test]
fn creation_and_counters_double_independently_for_the_nonactive_player() {
    let mut sc = scene();
    sc.card(B, Battlefield, "Trial Mirror");
    sc.card(B, Battlefield, "Trial Hawk");
    sc.card(A, Battlefield, "Trial Captain");
    let mut s = Script::new(sc.build());
    s.cast(NAME).pass_all();
    assert_eq!(counts(&s, A), [4]);
    assert_eq!(counts(&s, B), [4, 4]);
    let last_created = s
        .events
        .iter()
        .rposition(|e| matches!(e, Event::TokenCreated { .. }))
        .unwrap();
    let first_counter = s
        .events
        .iter()
        .position(|e| matches!(e, Event::CountersPut { .. }))
        .unwrap();
    assert!(last_created < first_counter);
}

#[test]
fn different_controllers_stats_and_cleanup_are_blocked() {
    for bad in [
        TIDE.replace("CardPower", "CardToughness"),
        TIDE.replace("Card.RememberedPlayerCtrl", "Card.YouCtrl"),
        TIDE.replace("Placer$ Player.IsRemembered", "Placer$ You"),
        TIDE.replace("ClearImprinted$ True", "ClearImprinted$ False"),
    ] {
        let lib = card_db::forge::Library::build(
            &[("trial".into(), bad)],
            &[(TOKEN.0.into(), TOKEN.1.into())],
            None,
        );
        assert!(lib.blocked_tokens.is_empty());
        assert!(!lib.blocked.is_empty());
    }
}
