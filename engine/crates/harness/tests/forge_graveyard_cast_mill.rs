//! D-1646. See docs/rules-notes/d1646-graveyard-cast-mill.md.
use card_model::describe::rules_text;
use engine_core::{
    ChoiceKind, GameConfig, OptionDesc, PlayerId, Response, testing::Scenario, turn::Step,
    zones::Zone::*,
};
use harness::{forge_test_blockers, forge_test_catalog, load_json, save_json, script::Script};

const A: PlayerId = PlayerId(0);
const B: PlayerId = PlayerId(1);
const NAME: &str = "Test Midnight Gull";
const GULL: &str = "Name:Test Midnight Gull\nManaCost:2 U\nTypes:Creature Bird\nPT:2/3\n\
T:Mode$ SpellCast | ValidCard$ Card.withCascade | ValidActivatingPlayer$ You | TriggerZones$ Graveyard | Execute$ Wake | TriggerDescription$ Text.\n\
SVar:Wake:DB$ ChangeZone | Defined$ Self | Origin$ Graveyard | Destination$ Hand\n\
Oracle:Whenever you cast a spell with cascade, return this card from your graveyard to your hand.";
const WATCH: &str = "Name:Test Foam Crab\nManaCost:G\nTypes:Creature Crab\nPT:1/2\n\
T:Mode$ Milled | ValidCard$ Card.nonLand | ValidPlayer$ Opponent | OptionalDecider$ You | TriggerZones$ Graveyard | PresentZone$ Graveyard | IsPresent$ Card.StrictlySelf | Execute$ Rise | TriggerDescription$ Text.\n\
SVar:Rise:DB$ ChangeZone | Origin$ Graveyard | Destination$ Hand\n\
Oracle:Whenever an opponent mills a nonland card, if this card is in your graveyard, you may return it to your hand.";
const CRAB: &str = "Test Foam Crab";
const WATER: &str = "Name:Test Moon Tide\nManaCost:0\nTypes:Enchantment\nK:Cascade\nOracle:Cascade";
const FIELD: &str = "Name:Test Moon Field\nManaCost:0\nTypes:Enchantment\nOracle:Text.";
const GRANT: &str = "Name:Test Moon Gem\nManaCost:3\nTypes:Artifact\nS:Mode$ Continuous | Affected$ Enchantment.YouCtrl+YouOwn+wasCastFromHand | AffectedZone$ Stack | AddKeyword$ Cascade | Description$ Text.\nOracle:Text.";
const MIST: &str = "Name:Test Moon Mist\nManaCost:0\nTypes:Instant\nA:SP$ Mill | ValidTgts$ Player | NumCards$ 2 | SpellDescription$ Text.\nOracle:Text.";
const CHIEF: &str =
    "Name:Test Oak Sage\nManaCost:0\nTypes:Legendary Creature Treefolk\nPT:1/2\nOracle:Text.";
const BEAR: &str = "Name:Test Ice Bear\nManaCost:0\nTypes:Creature Bear\nPT:2/2\nOracle:Text.";
const TWO: &str = "Name:Test Ice Frog\nManaCost:G U\nTypes:Creature Frog\nPT:1/2\nOracle:Text.";
const WALKER: &str = "Name:Test Rune Poet\nManaCost:0\nTypes:Legendary Planeswalker Poet\nLoyalty:5\nA:AB$ GainLife | Cost$ AddCounter<1/LOYALTY> | Planeswalker$ True | LifeAmount$ 2 | SpellDescription$ Text.\nOracle:Text.";
const EXILE: &str = "Name:Test Winter Gust\nManaCost:0\nTypes:Instant\nA:SP$ ChangeZone | Origin$ Graveyard | Destination$ Exile | ValidTgts$ Creature | SpellDescription$ Text.\nOracle:Text.";

fn scene(gull: &str) -> Scenario {
    let mut sc = Scenario::new(
        GameConfig::commander(2),
        forge_test_catalog(
            &[
                gull, WATCH, WATER, FIELD, GRANT, MIST, CHIEF, BEAR, TWO, WALKER, EXILE,
            ],
            &[],
        ),
        1646,
    );
    sc.turn(A, Step::PrecombatMain);
    sc.cards(A, Battlefield, &["Forest", "Island"]);
    sc
}
fn orders(s: &mut Script) {
    while matches!(
        s.kind(),
        ChoiceKind::OrderGraveyard | ChoiceKind::OrderTriggers
    ) {
        s.respond(Response::Order((0..s.options().len()).collect()));
    }
}
fn choose(s: &mut Script, yes: bool) {
    s.pick("return", |_, o| {
        *o == if yes {
            OptionDesc::Accept
        } else {
            OptionDesc::Decline
        }
    });
}

#[test]
fn one_cast_event_even_with_two_instances_of_cascade_or_a_grant() {
    for printed in [false, true] {
        for granted in [false, true] {
            let mut sc = scene(GULL);
            let id = sc.card(A, Graveyard, NAME);
            sc.card(B, Graveyard, NAME);
            sc.card(A, Battlefield, NAME);
            if granted {
                sc.card(A, Battlefield, "Test Moon Gem");
            }
            let name = if printed {
                "Test Moon Tide"
            } else {
                "Test Moon Field"
            };
            sc.card(A, Hand, name);
            let mut s = Script::new(sc.build());
            let text = rules_text(s.st.card_def(id)).join(" ");
            assert!(
                text.contains(
                    "cast a spell with cascade, return this card from your graveyard to your hand"
                ),
                "{text}"
            );
            s.cast(name);
            orders(&mut s);
            assert_eq!(
                s.st.stack.len(),
                1 + usize::from(printed) + usize::from(granted) + usize::from(printed || granted)
            );
            while s.st.stack.len() > 1 {
                s.pass_all();
            }
            assert_eq!(s.find(A, Hand, NAME).is_some(), printed || granted);
            assert!(s.find(B, Graveyard, NAME).is_some());
            assert!(s.find(A, Battlefield, NAME).is_some());
        }
    }
}

#[test]
fn a_card_that_left_cannot_be_recovered_by_the_old_cast_trigger() {
    let mut sc = scene(&GULL.replace("Card.withCascade", "Creature"));
    let id = sc.card(A, Graveyard, NAME);
    sc.cards(A, Hand, &["Test Ice Bear", "Test Winter Gust"]);
    let mut s = Script::new(sc.build());
    s.cast("Test Ice Bear");
    assert_eq!(s.st.stack.len(), 2);
    s.cast("Test Winter Gust")
        .target_object(id)
        .pass_all()
        .pass_all();
    assert!(s.find(A, Exile, NAME).is_some());
    assert!(s.find(A, Hand, NAME).is_none());
}

#[test]
fn direct_cast_filters_check_spell_types_colors_and_ownership() {
    for (filter, spell) in [
        ("Card.MultiColor", "Test Ice Frog"),
        ("Card.Historic", "Test Oak Sage"),
        ("Card.nonCreature", "Test Moon Field"),
        ("Card.Planeswalker", "Test Rune Poet"),
        ("Card.IsCommander+YouOwn", "Test Oak Sage"),
        ("Card.!wasCastFromYourHand", "Test Oak Sage"),
    ] {
        let command = filter.contains("IsCommander") || filter.contains("wasCast");
        let mut card = GULL
            .replace("Card.withCascade", filter)
            .replace("Execute$ Wake", "OptionalDecider$ You | Execute$ Wake")
            .replace("return this card", "you may return this card");
        if command {
            card = card
                .replace(
                    "Destination$ Hand",
                    "Destination$ Battlefield | Tapped$ True",
                )
                .replace("to your hand", "to the battlefield tapped");
        }
        let mut sc = scene(&card);
        sc.card(A, Graveyard, NAME);
        sc.card(A, Hand, "Test Ice Bear");
        if command {
            sc.commander(A, Command, spell);
        } else {
            sc.card(A, Hand, spell);
        }
        let mut s = Script::new(sc.build());
        s.cast("Test Ice Bear");
        assert_eq!(s.st.stack.len(), 1, "{filter}");
        s.pass_all().cast(spell).pay();
        assert_eq!(s.st.stack.len(), 2, "{filter}");
        s.pass_all();
        assert_eq!(s.kind(), ChoiceKind::MayAbility);
        choose(&mut s, true);
        let id = s
            .find(A, if command { Battlefield } else { Hand }, NAME)
            .unwrap();
        assert_eq!(s.st.object(id).tapped, command);
    }
}

#[test]
fn cast_ordinals_are_checked_when_cast_and_mana_returns_offer_one_payment() {
    let card = GULL
        .replace(
            "Card.withCascade",
            "Creature | CheckSVar$ Count | SVarCompare$ EQ2 | NoResolvingCheck$ True",
        )
        .replace(
            "SVar:Wake:DB$ ChangeZone",
            "SVar:Count:Count$ThisTurnCast_Creature.YouCtrl\nSVar:Wake:AB$ ChangeZone | Cost$ U",
        )
        .replace(
            "return this card",
            "you may pay {U}. If you do, return this card",
        );
    for pay in [false, true] {
        let mut sc = scene(&card);
        sc.card(A, Graveyard, NAME);
        sc.cards(
            A,
            Hand,
            &["Test Ice Bear", "Test Moon Field", "Test Oak Sage"],
        );
        let mut s = Script::new(sc.build());
        s.cast("Test Ice Bear")
            .pass_all()
            .cast("Test Moon Field")
            .pass_all()
            .cast("Test Oak Sage");
        assert_eq!(s.st.stack.len(), 2);
        s.pass_all();
        assert_eq!(s.kind(), ChoiceKind::PayUnlessCost);
        choose(&mut s, pay);
        s.pay();
        assert_eq!(s.find(A, Hand, NAME).is_some(), pay);
    }
}

#[test]
fn one_trigger_per_nonland_rechecks_the_same_graveyard_card_before_the_prompt() {
    for (player, cards, count) in [
        (A, ["Test Ice Bear", "Test Oak Sage"], 0),
        (B, ["Island", "Forest"], 0),
        (B, ["Island", "Test Oak Sage"], 1),
        (B, ["Test Ice Bear", "Test Oak Sage"], 2),
    ] {
        let mut sc = scene(GULL);
        let id = sc.card(A, Graveyard, CRAB);
        sc.card(A, Battlefield, CRAB);
        sc.card(A, Hand, "Test Moon Mist");
        sc.cards(player, Library, &cards);
        let mut s = Script::new(sc.build());
        let text = rules_text(s.st.card_def(id)).join(" ");
        assert!(text.contains("mills a nonland card, if this card is in your graveyard, you may return it to your hand"),"{text}");
        s.cast("Test Moon Mist").target_player(player).pass_all();
        orders(&mut s);
        assert_eq!(s.st.stack.len(), count);
        if count == 0 {
            continue;
        }
        s.pass_all();
        assert_eq!(s.kind(), ChoiceKind::MayAbility);
        let mut saved = Script::new(load_json(&save_json(&s.st)).unwrap());
        for game in [&mut s, &mut saved] {
            choose(game, true);
            if count == 2 {
                game.pass_all();
            }
            assert_eq!(game.kind(), ChoiceKind::Priority);
            assert!(game.st.stack.is_empty());
            assert!(game.find(A, Hand, CRAB).is_some());
        }
        assert_eq!(s.st.state_hash(), saved.st.state_hash());
    }
}

#[test]
fn reject_relaxed_presence_other_zones_and_unmatched_optional_decisions() {
    for bad in [
        GULL.replace("Card.withCascade", "Card.withCascade+Red"),
        GULL.replace(
            "ValidActivatingPlayer$ You",
            "ValidActivatingPlayer$ Player",
        ),
        GULL.replace("Defined$ Self", "Defined$ Targeted"),
        GULL.replace("Execute$ Wake", "OptionalDecider$ You | Execute$ Wake"),
        GULL.replace("Destination$ Hand", "Destination$ Hand | SubAbility$ Wake"),
        WATCH.replace("Card.StrictlySelf", "Card"),
        WATCH.replace("PresentZone$ Graveyard", "PresentZone$ Exile"),
        WATCH.replace("OptionalDecider$ You", "OptionalDecider$ Opponent"),
    ] {
        assert!(!forge_test_blockers(&bad).is_empty(), "{bad}");
    }
}
