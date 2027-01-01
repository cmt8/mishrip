//! D-1246. See docs/rules-notes/d1246-token-exile-cost.md.
use card_model::describe::rules_text;
use engine_core::{
    ChoiceKind, Event, GameConfig, ObjectId, OptionDesc, PlayerId, Response, layers::chars,
    testing::Scenario, turn::Step, zones::Zone::*,
};
use harness::{forge_test_catalog, load_json, save_json, script::Script};
const A: PlayerId = PlayerId(0);
const B: PlayerId = PlayerId(1);
const NAME: &str = "Test Clay Kiln";
const PART: &str = "Test Clay Runner";
const KILL: &str = "Test Clay Fall";
const KILN: &str = r#"Name:Test Clay Kiln
ManaCost:3
Types:Artifact Vehicle
PT:1/2
A:AB$ Token | Cost$ 1 Exile<1/CARDNAME> Exile<2/Artifact.Creature+Other;Vehicle.Other/other parts and/or wagons> | TokenScript$ test_carrier | RememberTokens$ True | SubAbility$ Watch | SpellDescription$ Text.
SVar:Watch:DB$ Effect | Triggers$ Leaves | RememberObjects$ ExiledCards.Other | ForgetOnMoved$ Exile | ImprintCards$ Remembered | Duration$ Permanent | SubAbility$ Forget
SVar:Leaves:Mode$ ChangesZone | Origin$ Battlefield | Destination$ Any | ValidCard$ Card.IsImprinted | Execute$ Restore | TriggerZones$ Command | TriggerDescription$ Text.
SVar:Restore:DB$ ChangeZone | Defined$ Remembered | Origin$ Exile | Destination$ Battlefield | Tapped$ True
SVar:Forget:DB$ Cleanup | ClearRemembered$ True
Oracle:{1}, Exile this Vehicle and two other artifact creatures and/or Vehicles you control: Create a token. When that token leaves the battlefield, return the other exiled cards to the battlefield tapped under their owners' control."#;
const CARRIER: (&str, &str) = (
    "test_carrier",
    "Name:Test Clay Carrier\nManaCost:no cost\nTypes:Artifact Creature Construct\nPT:4/4\nColors:all\nText:CARDNAME is all colors.\nK:Flying\nOracle:Flying",
);
const RUNNER: &str =
    "Name:Test Clay Runner\nManaCost:3\nTypes:Artifact Creature Golem\nPT:2/2\nOracle:";
const FUEL: &str = "Name:Test Clay Fuel\nManaCost:0\nTypes:Artifact Creature Construct\nPT:1/1\nA:AB$ Mana | Cost$ Sac<1/CARDNAME> | Produced$ G | SpellDescription$ Text.\nOracle:Text.";
const TAKE: &str = "Name:Test Clay Loan\nManaCost:0\nTypes:Instant\nA:SP$ GainControl | ValidTgts$ Permanent | SpellDescription$ Text.\nOracle:Text.";
const KNOCK: &str = "Name:Test Clay Fall\nManaCost:0\nTypes:Instant\nA:SP$ Destroy | ValidTgts$ Creature | SpellDescription$ Text.\nOracle:Text.";
const STOP: &str = "Name:Test Clay Hush\nManaCost:0\nTypes:Instant\nA:SP$ Counter | TargetType$ Activated | ValidTgts$ Card | SpellDescription$ Text.\nOracle:Text.";
const DENY: &str = "Name:Test Clay Night\nManaCost:0\nTypes:Instant\nA:SP$ Counter | ValidTgts$ Card,Emblem | TargetType$ Triggered | SpellDescription$ Text.\nOracle:Text.";
const MORE: &str = "Name:Test Clay Echo\nManaCost:0\nTypes:Artifact\nR:Event$ CreateToken | ActiveZones$ Battlefield | ValidToken$ Card.YouCtrl | ReplaceWith$ More | Description$ Text.\nSVar:More:DB$ ReplaceToken | Type$ Amount\nOracle:Text.";
const COPY: &str = "Name:Test Clay Twin\nManaCost:0\nTypes:Instant\nA:SP$ CopySpellAbility | TargetType$ Activated | ValidTgts$ Card,Emblem | SpellDescription$ Text.\nOracle:Copy target activated ability.";

fn scene() -> (Scenario, ObjectId) {
    let mut sc = Scenario::new(
        GameConfig::commander(2),
        forge_test_catalog(
            &[KILN, RUNNER, FUEL, TAKE, KNOCK, STOP, DENY, MORE, COPY],
            &[CARRIER],
        ),
        1246,
    );
    sc.turn(A, Step::PrecombatMain);
    for p in [A, B] {
        sc.library(p, "Forest", 6);
    }
    let kiln = sc.card(A, Battlefield, NAME);
    sc.cards(A, Hand, &[KILL, KILL]);
    (sc, kiln)
}
fn available(s: &Script, source: ObjectId) -> bool {
    s.has(|_, o| matches!(o,OptionDesc::ActivateAbility{source:id,..} if *id==source))
}
fn pay(s: &mut Script, source: ObjectId) {
    s.pick(
        "activate kiln",
        |_, o| matches!(o,OptionDesc::ActivateAbility{source:id,..} if *id==source),
    )
    .pay();
    assert_eq!(s.kind(), ChoiceKind::ExilePermanents);
    assert!(!s.options().contains(&OptionDesc::Card { card: source }));
    assert_eq!(s.options().len(), 2);
    s.respond(Response::Pick(vec![0, 1]));
    assert_eq!(s.kind(), ChoiceKind::Priority);
}
fn tokens(s: &Script) -> Vec<ObjectId> {
    s.st.zones
        .battlefield
        .iter()
        .copied()
        .filter(|&id| s.st.object(id).is_token)
        .collect()
}
fn parts() -> (Scenario, ObjectId) {
    let (mut sc, id) = scene();
    sc.cards(A, Battlefield, &[PART, PART, "Forest"]);
    (sc, id)
}
fn kill(s: &mut Script, id: ObjectId) {
    s.cast(KILL).target_object(id).pay().pass_all();
}

#[test]
fn activation_reserves_the_source_and_two_distinct_controlled_permanents_through_mana_payment() {
    for (land, spare) in [(false, false), (false, true), (true, false), (true, true)] {
        let (mut sc, id) = scene();
        sc.card(B, Battlefield, PART);
        sc.card(A, Battlefield, "Test Clay Echo");
        sc.card(A, Battlefield, "Test Clay Fuel");
        if land {
            sc.card(A, Battlefield, "Forest");
        }
        if spare {
            sc.card(A, Battlefield, PART);
        }
        let s = Script::new(sc.build());
        assert_eq!(available(&s, id), land && spare);
    }
}

#[test]
fn a_stolen_payment_returns_to_its_owner_and_a_different_permanent_can_share_the_source_name() {
    let (mut sc, id) = scene();
    sc.cards(A, Battlefield, &["Forest", NAME]);
    let other = sc.card(B, Battlefield, PART);
    sc.card(A, Hand, "Test Clay Loan");
    sc.card(B, Hand, "Test Clay Loan");
    let mut s = Script::new(sc.build());
    let words = rules_text(s.st.card_def(id)).join(" ");
    assert!(
        words.contains("and two other artifact creatures and/or Vehicles you control")
            && words.contains("leaves the battlefield")
            && words.contains("tapped under their owners"),
        "{words}"
    );
    let original = s.st.object(id).card_instance;
    assert!(!available(&s, id));
    s.cast("Test Clay Loan").target_object(other).pass_all();
    pay(&mut s, id);
    assert_eq!(s.st.zones.exile.len(), 3);
    let paid = &s.st.stack[0].remembered;
    assert_eq!(paid.len(), 2);
    assert!(
        paid.iter()
            .all(|&card| s.st.object(card).card_instance != original)
    );
    let mut saved = Script::new(load_json(&save_json(&s.st)).unwrap());
    for g in [&mut s, &mut saved] {
        g.pass_all();
        let token = tokens(g)[0];
        assert_eq!(chars(&g.st, token).colors, card_model::Color::ALL);
        g.pass()
            .cast("Test Clay Loan")
            .target_object(token)
            .pass_all();
        assert_eq!(chars(&g.st, token).controller, B);
        kill(g, token);
        assert_eq!(g.st.stack.last().unwrap().controller, A);
        g.pass_all();
        for (owner, name) in [(A, NAME), (B, PART)] {
            let card = g.find(owner, Battlefield, name).unwrap();
            assert_eq!(chars(&g.st, card).controller, owner);
            assert!(g.st.object(card).tapped);
        }
        assert_eq!(g.st.zones.exile.len(), 1);
        assert_eq!(g.st.object(g.st.zones.exile[0]).card_instance, original);
    }
    assert_eq!(s.st.state_hash(), saved.st.state_hash());
}
#[test]
fn countering_the_activation_keeps_every_cost_card_in_exile() {
    let (mut sc, id) = parts();
    sc.card(A, Hand, "Test Clay Hush");
    let mut s = Script::new(sc.build());
    pay(&mut s, id);
    let ability = s.st.stack[0].id;
    s.cast("Test Clay Hush").target_object(ability).pass_all();
    assert!(tokens(&s).is_empty() && s.st.delayed.is_empty());
    assert_eq!(s.st.zones.exile.len(), 3);
}
#[test]
fn doubling_tokens_gives_one_delayed_trigger_and_countering_it_is_final() {
    let (mut sc, id) = parts();
    sc.card(A, Battlefield, "Test Clay Echo");
    sc.card(A, Hand, "Test Clay Night");
    let mut s = Script::new(sc.build());
    pay(&mut s, id);
    s.pass_all();
    let made = tokens(&s);
    assert_eq!(made.len(), 2);
    assert_eq!(s.st.delayed.len(), 1);
    kill(&mut s, made[1]);
    let event = s.st.stack[0].id;
    s.cast("Test Clay Night").target_object(event).pass_all();
    kill(&mut s, made[0]);
    assert!(s.st.stack.is_empty());
    assert_eq!(s.st.zones.exile.len(), 3);
}
#[test]
fn copying_an_activation_reuses_the_cost_cards_but_sets_up_independent_triggers() {
    let (mut sc, id) = parts();
    sc.card(A, Hand, "Test Clay Twin");
    let mut s = Script::new(sc.build());
    pay(&mut s, id);
    let ability = s.st.stack[0].id;
    s.cast("Test Clay Twin")
        .target_object(ability)
        .pass_all()
        .pass_all()
        .pass_all();
    let made = tokens(&s);
    assert_eq!(made.len(), 2);
    assert_eq!(s.st.delayed.len(), 2);
    for token in made {
        kill(&mut s, token);
        assert_eq!(s.st.stack.len(), 1);
        s.pass_all();
        assert_eq!(s.st.zones.exile.len(), 1);
    }
    assert_eq!(s.count(|e| matches!(e, Event::CopiedOnStack { .. })), 1);
}
#[test]
fn mismatched_links_and_overlapping_payments_fail_closed() {
    let token = [CARRIER].map(|(k, v)| (k.to_owned(), v.to_owned()));
    for bad in [
        KILN.replace("ExiledCards.Other", "ExiledCards"),
        KILN.replace("Vehicle.Other", "Vehicle"),
        KILN.replace("Exile<1/CARDNAME> ", ""),
        KILN.replace("ImprintCards$ Remembered", "ImprintCards$ Self"),
        KILN.replace("Card.IsImprinted", "Card.IsRemembered"),
        KILN.replace("Tapped$ True", "Tapped$ False"),
        KILN.replace("Destination$ Any", "Destination$ Graveyard"),
        KILN.replace("ClearRemembered$ True", "ClearRemembered$ False"),
    ] {
        let lib = card_db::forge::Library::build(&[("test".into(), bad.clone())], &token, None);
        assert_eq!(lib.unreadable, 0);
        assert!(!lib.blocked.is_empty(), "{bad}");
    }
}
#[test]
fn tokens_can_pay_but_do_not_return_and_a_second_created_token_stays_in_play() {
    let (mut sc, id) = scene();
    sc.cards(A, Battlefield, &[PART, "Forest", "Test Clay Echo"]);
    let token = sc.card(A, Battlefield, PART);
    sc.st.objects.get_mut(&token).unwrap().is_token = true;
    let mut s = Script::new(sc.build());
    pay(&mut s, id);
    assert_eq!(s.st.zones.exile.len(), 2);
    s.pass_all();
    let made = tokens(&s);
    assert_eq!(made.len(), 2);
    kill(&mut s, made[0]);
    s.pass_all();
    assert_eq!(tokens(&s), [made[1]]);
    assert!(!s.st.object(made[1]).tapped);
    let returned = s.find(A, Battlefield, PART).unwrap();
    assert!(s.st.object(returned).tapped);
    assert_eq!(s.st.zones.exile.len(), 1);
    assert!(s.st.delayed.is_empty());
}

#[test]
fn the_color_reminder_must_match_a_token_with_all_five_colors() {
    for (token, ok) in [
        (CARRIER.1.replace("CARDNAME", "This creature"), true),
        (CARRIER.1.replace("Colors:all", "Colors:blue"), false),
        (CARRIER.1.replace("Colors:all", "Colors:all,red"), false),
        (
            CARRIER.1.replace("all colors.", "all colors. Draw a card."),
            false,
        ),
    ] {
        let key = CARRIER.0;
        let lib = card_db::forge::Library::build(
            &[("test".into(), KILN.into())],
            &[(key.into(), token.clone())],
            None,
        );
        assert_eq!(lib.tokens.contains_key(key), ok, "{token}");
        assert_eq!(lib.cards.contains_key(NAME), ok, "{token}");
    }
    let lib = card_db::forge::Library::build(&[("test".into(), CARRIER.1.into())], &[], None);
    assert!(!lib.blocked.is_empty());
}
