//! D-700. See docs/rules-notes/d700-token-return.md.
mod knowledge;
use card_model::{CardDefId, CounterKind, FaceDown, describe::rules_text};
use engine_core::{
    GameConfig, ObjectId, PlayerId,
    client::{EventView, Seat},
    player_view, seat_view,
    testing::Scenario,
    turn::Step,
    zones::Zone::*,
};
use harness::{forge_test_catalog, load_json, save_json, script::Script};
const A: PlayerId = PlayerId(0);
const B: PlayerId = PlayerId(1);
const NAME: &str = "Test Hidden Keeper";
const KEEPER: &str = "Name:Test Hidden Keeper\nManaCost:3\nTypes:Legendary Planeswalker Ajani\nLoyalty:3\n\
A:AB$ Dig | Cost$ AddCounter<1/LOYALTY> | Planeswalker$ True | DigNum$ 1 | ChangeNum$ 1 | DestinationZone$ Exile | RememberChanged$ True | ExileFaceDown$ True | SubAbility$ Make | SpellDescription$ Text.\n\
SVar:Make:DB$ Token | TokenScript$ test_lynx | ImprintTokens$ True | SubAbility$ Watch\n\
SVar:Watch:DB$ Effect | Triggers$ Left | StaticAbilities$ Look | RememberObjects$ RememberedLKI | ForgetOnMoved$ Exile | ImprintCards$ Imprinted | Duration$ Permanent | SubAbility$ Forget\n\
SVar:Forget:DB$ Cleanup | ClearRemembered$ True | ClearImprinted$ True\n\
SVar:Left:Mode$ ChangesZone | Origin$ Battlefield | Destination$ Any | ValidCard$ Card.IsImprinted | Execute$ Fetch | TriggerZones$ Command | TriggerDescription$ Text.\n\
SVar:Fetch:DB$ ChangeZone | Defined$ RememberedLKI | Origin$ Exile | Destination$ Hand | SubAbility$ Close\n\
SVar:Close:DB$ ChangeZone | Defined$ Self | Origin$ Command | Destination$ Exile\n\
SVar:Look:Mode$ Continuous | MayLookAt$ You | Affected$ Card.IsRemembered | AffectedZone$ Exile | Description$ Text.\n\
Oracle:[+1]: Exile a card face down and look at it. Create a token. When that token leaves the battlefield, put the exiled card into your hand.";
const TOKENS: [(&str, &str); 1] = [(
    "test_lynx",
    "Name:Test Secret Lynx\nManaCost:no cost\nTypes:Creature Cat\nColors:white\nPT:2/1\nOracle:",
)];
const BREAK: &str = "Name:Test Hidden Hammer\nManaCost:0\nTypes:Instant\nA:SP$ Destroy | ValidTgts$ Permanent | SpellDescription$ Text.\nOracle:Text.";
const TAKE: &str = "Name:Test Hidden Loan\nManaCost:0\nTypes:Instant\nA:SP$ GainControl | ValidTgts$ Permanent | SpellDescription$ Text.\nOracle:Text.";
const DENY: &str = "Name:Test Hidden Silence\nManaCost:0\nTypes:Instant\nA:SP$ Counter | ValidTgts$ Card,Emblem | TargetType$ Triggered | SpellDescription$ Text.\nOracle:Text.";
const SWEEP: &str = "Name:Test Lynx Hunt\nManaCost:0\nTypes:Sorcery\nA:SP$ DestroyAll | ValidCards$ Creature | SpellDescription$ Text.\nOracle:Text.";
const DOUBLE: &str = "Name:Test Split Echo\nManaCost:0\nTypes:Artifact\nR:Event$ CreateToken | ActiveZones$ Battlefield | ValidToken$ Card.YouCtrl | ReplaceWith$ More | Description$ Text.\nSVar:More:DB$ ReplaceToken | Type$ Amount\nOracle:Text.";
fn scene() -> Scenario {
    let mut sc = Scenario::new(
        GameConfig::commander(2),
        forge_test_catalog(&[KEEPER, BREAK, TAKE, DENY, SWEEP, DOUBLE], &TOKENS),
        700,
    );
    sc.turn(A, Step::PrecombatMain);
    sc.library(B, "Forest", 10);
    let src = sc.card(A, Battlefield, NAME);
    sc.counters(src, CounterKind::LOYALTY, 3);
    sc.cards(
        A,
        Hand,
        &[
            "Test Hidden Hammer",
            "Test Hidden Hammer",
            "Test Hidden Hammer",
            "Test Hidden Silence",
            "Test Lynx Hunt",
        ],
    );
    sc.cards(B, Hand, &["Test Hidden Loan", "Test Hidden Loan"]);
    sc
}
fn tokens(s: &Script) -> Vec<ObjectId> {
    s.st.zones
        .battlefield
        .iter()
        .copied()
        .filter(|&id| s.st.object(id).is_token)
        .collect()
}
#[test]
fn cr_406_3_the_controller_looks_once_and_keeps_access_after_both_change_control() {
    let mut hidden = None;
    for name in ["Island", "Swamp"] {
        let mut sc = scene();
        let top = sc.card(A, Library, name);
        let start = sc.build();
        let actual = start.object(top).card;
        let mut s = Script::new(start.clone());
        let src = s.find(A, Battlefield, NAME).unwrap();
        let words = rules_text(s.st.card_def(src)).join(" ");
        assert!(
            words.contains("face down and look at it")
                && words.contains("When that token leaves the battlefield"),
            "{words}"
        );
        s.activate(NAME).pay().pass_all();
        let token = tokens(&s)[0];
        assert_eq!(s.st.object(src).counters_of(CounterKind::LOYALTY), 4);
        s.pass()
            .cast("Test Hidden Loan")
            .target_object(token)
            .pay()
            .pass_all()
            .pass()
            .cast("Test Hidden Loan")
            .target_object(src)
            .pay()
            .pass_all();
        let mut observations = Vec::new();
        for seat in [Seat::Player(A), Seat::Player(B), Seat::Spectator] {
            let mut stream = EventView::new(&start, seat);
            let mut model = knowledge::Model::new(&start, seat);
            let mut seen = Vec::new();
            for e in &s.events {
                let part = stream.redact(std::slice::from_ref(e));
                model.check(e, &part);
                seen.extend(part);
            }
            let visible = seen
                .iter()
                .any(|e| matches!(e,engine_core::Event::Identified{card,..} if *card==actual));
            assert_eq!(visible, seat == Seat::Player(A));
            let view = seat_view(&s.st, seat);
            model.check_view(&s.st, &view);
            assert_eq!(view.exile[0].card, CardDefId::FORETOLD);
            assert_eq!(
                view.exile[0].underneath,
                (seat == Seat::Player(A)).then_some(actual)
            );
            if seat != Seat::Player(A) {
                observations.push((view, seen));
            }
        }
        if let Some(old) = hidden {
            assert_eq!(old, observations);
        }
        hidden = Some(observations);
        s.cast("Test Hidden Hammer")
            .target_object(src)
            .pay()
            .pass_all();
        let mut saved = Script::new(load_json(&save_json(&s.st)).unwrap());
        for g in [&mut s, &mut saved] {
            assert_eq!(player_view(&g.st, A).exile[0].underneath, Some(actual));
            g.cast("Test Hidden Hammer")
                .target_object(token)
                .pay()
                .pass_all();
            assert_eq!(g.st.stack.last().unwrap().controller, A);
            g.pass_all();
            assert!(g.find(A, Hand, name).is_some());
            assert!(g.st.zones.exile.is_empty());
        }
        assert_eq!(s.st.state_hash(), saved.st.state_hash());
    }
}
#[test]
fn cr_603_7b_only_one_trigger_even_for_two_simultaneous_departures() {
    let mut sc = scene();
    sc.card(A, Library, "Island");
    sc.card(A, Battlefield, "Test Split Echo");
    let mut s = Script::new(sc.build());
    s.activate(NAME).pay().pass_all();
    assert_eq!(tokens(&s).len(), 2);
    assert_eq!(s.st.zones.exile.len(), 1);
    s.cast("Test Lynx Hunt").pay().pass_all();
    assert_eq!(s.st.stack.len(), 1);
    s.pass_all();
    assert!(s.find(A, Hand, "Island").is_some());
}
#[test]
fn cr_603_7b_a_countered_return_is_spent() {
    let mut sc = scene();
    sc.card(A, Library, "Swamp");
    sc.card(A, Battlefield, "Test Split Echo");
    let mut s = Script::new(sc.build());
    s.activate(NAME).pay().pass_all();
    let ids = tokens(&s);
    s.cast("Test Hidden Hammer")
        .target_object(ids[1])
        .pay()
        .pass_all();
    let trig = s.st.stack.last().unwrap().id;
    s.cast("Test Hidden Silence")
        .target_object(trig)
        .pay()
        .pass_all()
        .cast("Test Hidden Hammer")
        .target_object(ids[0])
        .pay()
        .pass_all();
    assert!(s.st.stack.is_empty() && s.st.delayed.is_empty());
    assert_eq!(
        s.st.object(s.st.zones.exile[0]).face_down,
        Some(FaceDown::Exiled)
    );
}
#[test]
fn cr_609_3_empty_library_still_creates_a_token() {
    let mut s = Script::new(scene().build());
    s.activate(NAME).pay().pass_all();
    assert!(s.st.zones.exile.is_empty());
    assert_eq!(tokens(&s).len(), 1);
}
#[test]
fn unrelated_looks_or_mismatched_departures_stay_blocked() {
    let token = TOKENS.map(|(k, v)| (k.to_owned(), v.to_owned()));
    for bad in [
        KEEPER.replace("MayLookAt$ You", "MayLookAt$ Opponent"),
        KEEPER.replace("Card.IsImprinted", "Card.Self"),
        KEEPER.replace("ImprintTokens$ True", "ImprintTokens$ False"),
        KEEPER.replace("Destination$ Hand", "Destination$ Library"),
    ] {
        let lib = card_db::forge::Library::build(&[("test".into(), bad.clone())], &token, None);
        assert_eq!(lib.unreadable, 0);
        assert!(!lib.blocked.is_empty(), "{bad}");
    }
}
