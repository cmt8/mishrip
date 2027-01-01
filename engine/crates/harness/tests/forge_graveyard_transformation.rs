//! D-1249. See docs/rules-notes/d1249-graveyard-transformation.md.
use card_model::{CardType, Color, CounterKind, Keyword, describe::rules_text};
use engine_core::{
    ChoiceKind, GameConfig, ObjectId, OptionDesc, PlayerId, Response, layers::chars,
    testing::Scenario, turn::Step, zones::Zone::*,
};
use harness::{forge_test_catalog, load_json, save_json, script::Script};
const A: PlayerId = PlayerId(0);
const B: PlayerId = PlayerId(1);
const NAME: &str = "Test Quiet Reed";
const BACK: &str = "Test Singing Pool";
const FOX: &str = "Test Red Fox";
const FIN: &str = "Test Dart Fish";
const SPELL: &str = "Test Open Pool";
const CARD: &str = r#"Name:Test Quiet Reed
ManaCost:U
Types:Creature Frog
PT:2/3
T:Mode$ ChangesZone | Origin$ Graveyard | Destination$ Battlefield | ValidCard$ Card.Self+YouOwn,Creature.YouCtrl+YouOwn | Execute$ Shift | TriggerZones$ Battlefield | TriggerDescription$ Text.
T:Mode$ ChangesZone | Destination$ Battlefield | ValidCard$ Card.Self+wasCastFromYourGraveyardByYou,Creature.YouCtrl+wasCastFromYourGraveyardByYou | Execute$ Shift | TriggerZones$ Battlefield | Secondary$ True | TriggerDescription$ Text.
SVar:Shift:AB$ ChangeZone | Cost$ U | Origin$ Battlefield | Destination$ Exile | RememberChanged$ True | SubAbility$ Back
SVar:Back:DB$ ChangeZone | Defined$ Remembered | Origin$ Exile | Destination$ Battlefield | Transformed$ True | ForgetOtherRemembered$ True | SubAbility$ Wipe
SVar:Wipe:DB$ Cleanup | ClearRemembered$ True
AlternateMode:DoubleFaced
Oracle:Whenever this or another creature you control enters, if it entered from your graveyard or you cast it from your graveyard, you may pay {U}. If you do, exile this creature, then return it transformed under its owner's control.

ALTERNATE

Name:Test Singing Pool
ManaCost:no cost
Colors:blue,red
Types:Legendary Planeswalker Reed
Loyalty:5
A:AB$ Token | Cost$ AddCounter<2/LOYALTY> | Planeswalker$ True | TokenScript$ test_stream | TokenOwner$ You | ImprintTokens$ True | SubAbility$ Pour | SpellDescription$ Text.
SVar:Pour:DB$ Mill | Defined$ You | NumCards$ 2 | RememberMilled$ True | SubAbility$ Improve
SVar:Improve:DB$ PutCounter | Defined$ Imprinted | CounterType$ Flying | CounterNum$ 1 | ConditionDefined$ Remembered | ConditionPresent$ Card.Red | ConditionCompare$ GE1 | SubAbility$ Clear
SVar:Clear:DB$ Cleanup | ClearRemembered$ True | ClearImprinted$ True
A:AB$ Destroy | Cost$ SubCounter<1/LOYALTY> | Planeswalker$ True | ValidTgts$ Artifact,Enchantment | SpellDescription$ Text.
A:AB$ CopyPermanent | Cost$ SubCounter<5/LOYALTY> | Planeswalker$ True | Ultimate$ True | Defined$ ValidGraveyard Creature.YouOwn | SetPower$ 2 | SetToughness$ 4 | SetColor$ Blue,Red | SetCreatureTypes$ Fish | SpellDescription$ Text.
Oracle:+2: Make a Fish, then mill two cards. If a red card was milled this way, put a flying counter on that Fish.\n−1: Destroy target enchantment or artifact.\n−5: For each creature card in your graveyard, create a copy token with base power and toughness 2/4 that is a blue and red Fish."#;
const STREAM: (&str, &str) = (
    "test_stream",
    "Name:Test Stream\nManaCost:no cost\nColors:red,blue\nTypes:Creature Fish\nPT:1/1\nOracle:",
);
const RISE: &str = "Name:Test Open Pool\nManaCost:0\nTypes:Instant\nA:SP$ ChangeZone | Origin$ Graveyard | Destination$ Battlefield | ValidTgts$ Creature | GainControl$ True | SpellDescription$ Text.\nOracle:Put target creature card from a graveyard onto the battlefield under your control.";
const FOXY: &str =
    "Name:Test Red Fox\nManaCost:R\nTypes:Creature Fox\nPT:1/1\nK:Haste\nOracle:Haste";
const FISH: &str = "Name:Test Dart Fish\nManaCost:0\nTypes:Creature Fish\nPT:3/3\nK:Escape:U ExileFromGrave<1/Card.Other/other>\nOracle:Text.";
const KILL: &str = "Name:Test Drain Pond\nManaCost:0\nTypes:Instant\nA:SP$ Destroy | ValidTgts$ Creature | SpellDescription$ Text.\nOracle:Text.";
const DOUBLE: &str = "Name:Test Two Ponds\nManaCost:1\nTypes:Artifact\nR:Event$ CreateToken | ActiveZones$ Battlefield | ValidToken$ Card.YouCtrl | ReplaceWith$ Twice | Description$ Text.\nSVar:Twice:DB$ ReplaceToken | Type$ Amount\nOracle:Text.";
const REPLACE: &str = "Name:Test Frozen Pool\nManaCost:2\nTypes:Artifact\nR:Event$ Moved | ActiveZones$ Battlefield | Destination$ Graveyard | ValidCard$ Card.!token+OppOwn | ReplaceWith$ Away | Description$ Text.\nSVar:Away:DB$ ChangeZone | Defined$ ReplacedCard | Origin$ All | Destination$ Exile | Hidden$ True\nOracle:Text.";
fn scene() -> Scenario {
    let mut sc = Scenario::new(
        GameConfig::commander(2),
        forge_test_catalog(&[CARD, RISE, FOXY, FISH, KILL, DOUBLE, REPLACE], &[STREAM]),
        1249,
    );
    sc.turn(A, Step::PostcombatMain);
    sc.cards(A, Battlefield, &["Island", "Island", "Island"]);
    sc.cards(A, Hand, &[SPELL, SPELL, "Test Drain Pond"]);
    sc.library(B, "Forest", 6);
    sc
}
fn pay(s: &mut Script) {
    assert_eq!(s.kind(), ChoiceKind::PayUnlessCost);
    s.pick("pay", |_, o| *o == OptionDesc::Accept).pay();
}
fn flip(mut sc: Scenario) -> (Script, ObjectId) {
    let front = sc.card(A, Graveyard, NAME);
    let mut s = Script::new(sc.build());
    let text = rules_text(s.st.card_def(front)).join(" ");
    assert!(
        text.contains("from your graveyard or you cast it from your graveyard"),
        "{text}"
    );
    s.cast(SPELL)
        .target_object(front)
        .pay()
        .pass_all()
        .pass_all();
    pay(&mut s);
    let id = s.find(A, Battlefield, BACK).unwrap();
    assert_eq!(s.st.object(id).counters_of(CounterKind::LOYALTY), 5);
    (s, id)
}
#[test]
fn the_returned_card_satisfies_its_own_entry_condition() {
    flip(scene());
}
fn activate(s: &mut Script, id: ObjectId, slot: u16) {
    s.pick("loyalty",|_,o|matches!(o,OptionDesc::ActivateAbility{source,ability} if *source==id && ability.index==slot+1));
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
fn a_foreign_graveyard_and_a_hand_spell_do_not_qualify_but_escape_does() {
    let mut sc = scene();
    sc.card(A, Battlefield, NAME);
    sc.card(A, Hand, FIN);
    sc.cards(A, Graveyard, &[FIN, "Island"]);
    let foreign = sc.card(B, Graveyard, FOX);
    let mut s = Script::new(sc.build());
    s.cast(SPELL).target_object(foreign).pay().pass_all();
    let arrived = s.find(B, Battlefield, FOX).unwrap();
    assert_eq!(chars(&s.st, arrived).controller, A);
    assert!(s.st.stack.is_empty());
    s.cast(FIN).pay().pass_all();
    assert!(s.st.stack.is_empty());
    s.cast_with(FIN).pay();
    assert_eq!(s.kind(), ChoiceKind::ExileFromGraveyard);
    s.respond(Response::Pick(vec![0])).pass_all();
    assert_eq!(s.st.stack.len(), 1);
    s.pass_all();
    s.pick("decline", |_, o| *o == OptionDesc::Decline);
    assert!(s.find(A, Battlefield, NAME).is_some());
}
#[test]
fn a_removed_source_does_not_return_from_a_new_zone() {
    let mut sc = scene();
    let id = sc.card(A, Battlefield, NAME);
    let card = sc.card(A, Graveyard, FOX);
    let mut s = Script::new(sc.build());
    s.cast(SPELL).target_object(card).pay().pass_all();
    assert_eq!(s.st.stack.len(), 1);
    s.cast("Test Drain Pond")
        .target_object(id)
        .pay()
        .pass_all()
        .pass_all();
    pay(&mut s);
    assert!(s.find(A, Graveyard, NAME).is_some());
    assert!(s.find(A, Battlefield, BACK).is_none());
}
#[test]
fn a_mill_looks_for_any_matching_card_and_rewards_only_the_new_tokens() {
    for (n, exile) in [(0, false), (1, false), (2, false), (2, true)] {
        let mut sc = scene();
        let previous = sc.card(A, Battlefield, FOX);
        sc.st.objects.get_mut(&previous).unwrap().is_token = true;
        sc.card(A, Battlefield, "Test Two Ponds");
        for i in 0..2 {
            sc.card(A, Library, if i < n { FOX } else { "Island" });
        }
        let (mut s, id) = if exile {
            // This replacement also covers cards that would go to a
            // graveyard when an instant resolves.
            sc.card(B, Battlefield, "Test Frozen Pool");
            flip(sc)
        } else {
            flip(sc)
        };
        let words = rules_text(s.st.card_def(id)).join(" ");
        assert!(
            words.contains("mill two cards")
                && words.contains("if a red card was milled")
                && words.contains("For each creature card in your graveyard")
                && words.contains("a 2/4 blue and red Fish"),
            "{words}"
        );
        let mut saved = Script::new(load_json(&save_json(&s.st)).unwrap());
        for g in [&mut s, &mut saved] {
            activate(g, id, 0);
            g.pay().pass_all();
            while g.kind() == ChoiceKind::OrderGraveyard {
                g.respond(Response::Order((0..g.options().len()).collect()));
            }
            assert_eq!(tokens(g).len(), 3);
            assert_eq!(g.st.object(id).counters_of(CounterKind::LOYALTY), 7);
            for t in tokens(g) {
                let expected = n != 0 && t != previous;
                assert_eq!(
                    chars(&g.st, t).keywords.contains(&Keyword::Flying),
                    expected
                );
                assert_eq!(
                    g.st.object(t)
                        .counters_of(CounterKind::of_keyword(Keyword::Flying).unwrap()),
                    u32::from(expected)
                );
            }
            if exile {
                assert!(g.find(A, Exile, FOX).is_some());
            }
        }
        assert_eq!(s.st.state_hash(), saved.st.state_hash());
    }
}
#[test]
fn the_last_loyalty_can_put_the_source_in_the_group_of_creature_cards() {
    let mut sc = scene();
    let fox = sc.card(A, Graveyard, FOX);
    sc.card(B, Graveyard, FIN);
    sc.card(A, Graveyard, "Island");
    let (mut s, id) = flip(sc);
    activate(&mut s, id, 2);
    s.pay();
    assert!(s.find(A, Graveyard, NAME).is_some());
    s.pass_all();
    assert!(s.st.stack.is_empty());
    assert_eq!(s.st.object(fox).zone, Graveyard);
    let made = tokens(&s);
    assert_eq!(made.len(), 2);
    for t in made {
        let c = chars(&s.st, t);
        assert!(c.is(CardType::Creature));
        assert_eq!(c.subtypes, ["Fish"]);
        assert_eq!(c.colors, [Color::Blue, Color::Red]);
        assert_eq!((c.power, c.toughness), (Some(2), Some(4)));
        assert!(matches!(c.name.as_str(), NAME | FOX));
        assert_eq!(c.keywords.contains(&Keyword::Haste), c.name == FOX);
    }
}
#[test]
fn mismatched_filters_or_branches_cannot_rely_on_the_reviewed_corrections() {
    let token = [STREAM].map(|(k, v)| (k.to_owned(), v.to_owned()));
    for bad in [
        CARD.replace(
            "Card.Self+YouOwn,Creature.YouCtrl+YouOwn",
            "Card.Self,Creature.YouCtrl",
        ),
        CARD.replace("wasCastFromYourGraveyardByYou", "wasCastFromGraveyard"),
        CARD.replace("ConditionCompare$ GE1", "ConditionCompare$ EQ1"),
        CARD.replace("Defined$ Imprinted", "Defined$ Remembered"),
        CARD.replace("ImprintTokens$ True", "ImprintTokens$ False"),
        CARD.replace("ClearImprinted$ True", "ClearImprinted$ False"),
        CARD.replace(
            "ValidGraveyard Creature.YouOwn",
            "ValidGraveyard Creature.OppOwn",
        ),
        CARD.replace("SetPower$ 2", "SetPower$ 2 | TokenFoo$ True"),
    ] {
        let lib = card_db::forge::Library::build(&[("test".into(), bad.clone())], &token, None);
        assert_eq!(lib.unreadable, 0);
        assert!(!lib.blocked.is_empty(), "{bad}");
    }
}
#[test]
fn the_middle_loyalty_ability_destroys_a_legal_artifact() {
    let mut sc = scene();
    let artifact = sc.card(B, Battlefield, "Test Two Ponds");
    let (mut s, id) = flip(sc);
    activate(&mut s, id, 1);
    s.target_object(artifact).pay().pass_all();
    assert!(s.find(B, Graveyard, "Test Two Ponds").is_some());
    assert_eq!(s.st.object(id).counters_of(CounterKind::LOYALTY), 4);
}
#[test]
fn the_source_returns_under_its_owner_even_if_the_controller_paid() {
    let mut sc = scene();
    let source = sc.card(B, Battlefield, NAME);
    let o = sc.st.objects.get_mut(&source).unwrap();
    o.controller = A;
    o.last_controller = A;
    let other = sc.card(A, Graveyard, FOX);
    let mut s = Script::new(sc.build());
    s.cast(SPELL)
        .target_object(other)
        .pay()
        .pass_all()
        .pass_all();
    assert_eq!(s.who(), A);
    pay(&mut s);
    let walker = s.find(B, Battlefield, BACK).unwrap();
    assert_eq!(chars(&s.st, walker).controller, B);
}
