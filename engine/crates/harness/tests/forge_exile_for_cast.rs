//! D-1205. See docs/rules-notes/d1205-exile-for-cast.md.
use card_model::describe::rules_text;
use engine_core::{
    ChoiceKind, Event, GameConfig, ObjectId, OptionDesc, PlayerId, Response, testing::Scenario,
    turn::Step, zones::Zone::*,
};
use harness::{forge_test_blockers, forge_test_catalog, load_json, save_json, script::Script};

const A: PlayerId = PlayerId(0);
const B: PlayerId = PlayerId(1);
const C: PlayerId = PlayerId(2);
const NAME: &str = "Test Azure Lens";
const DIE: &str = "Test Amber Lens";
const WATCH: &str = "Test Black Lens";
const HORSE: &str = "Test Night Horse";
const BLUE: &str = "Test Crystal River";
const RED: &str = "Test Crystal Ridge";
const FROG: &str = "Test Crystal Frog";
const HERO: &str = "Test Silver Hero";

const AZURE: &str = "Name:Test Azure Lens\nManaCost:2\nTypes:Artifact\n\
 A:AB$ DigUntil | Cost$ T | ValidTgts$ Opponent | Valid$ Instant,Sorcery | FoundDestination$ Exile | RevealedDestination$ Exile | RememberRevealed$ True | RememberFound$ True | SubAbility$ Pay | SpellDescription$ Text.\n\
 SVar:Pay:DB$ Play | Defined$ Remembered | ValidSA$ Spell.Instant,Spell.Sorcery | ForgetPlayed$ True | Optional$ True | WithoutManaCost$ True | SubAbility$ Back\n\
 SVar:Back:DB$ ChangeZoneAll | Origin$ Exile | ChangeType$ Card.IsRemembered | Destination$ Library | RandomOrder$ True | LibraryPosition$ -1 | SubAbility$ Wipe\n\
 SVar:Wipe:DB$ Cleanup | ClearRemembered$ True\nOracle:Look for a prize. You may cast that card without paying its mana cost.";
const BLACK: &str = "Name:Test Black Lens\nManaCost:3\nTypes:Artifact\n\
 T:Mode$ SpellCast | ValidCard$ Card.Legendary+wasCastFromYourHandByYou | ValidActivatingPlayer$ You | TriggerZones$ Battlefield | Execute$ Search | TriggerDescription$ Text.\n\
 SVar:Search:DB$ DigUntil | Valid$ Card.nonLand+Legendary+cmcLTMax | Defined$ You | FoundDestination$ Exile | ImprintFound$ True | RevealedDestination$ Exile | RememberRevealed$ True | SubAbility$ Give\n\
 SVar:Max:TriggeredCard$CardManaCost\n\
 SVar:Give:DB$ Play | WithoutManaCost$ True | Optional$ True | ValidSA$ Spell | Defined$ Imprinted | SubAbility$ Home\n\
 SVar:Home:DB$ ChangeZoneAll | Origin$ Exile | Destination$ Library | ChangeType$ Card.IsRemembered | LibraryPosition$ -1 | RandomOrder$ True | SubAbility$ Clear\n\
 SVar:Clear:DB$ Cleanup | ClearImprinted$ True | ClearRemembered$ True\nOracle:Whenever you cast a legendary spell from your hand, find a lesser relic. You may cast that card without paying its mana cost.";
const NIGHT: &str = "Name:Test Night Horse\nManaCost:2\nTypes:Creature Horse\nPT:2/2\n\
 T:Mode$ DamageDone | ValidSource$ Card.Self | ValidTarget$ Player | CombatDamage$ True | TriggerZones$ Battlefield | Execute$ Run | TriggerDescription$ Text.\n\
 SVar:Run:DB$ DigUntil | Defined$ TriggeredTarget | Valid$ Instant,Sorcery | FoundDestination$ Exile | RevealedDestination$ Exile | RememberFound$ True | ImprintRevealed$ True | SubAbility$ Buy\n\
 SVar:Buy:DB$ Play | ValidZone$ Exile | Valid$ Instant.IsRemembered,Sorcery.IsRemembered | ValidSA$ Spell | Optional$ True | WithoutManaCost$ True | SubAbility$ Restore\n\
 SVar:Restore:DB$ ChangeZoneAll | ChangeType$ Card.IsImprinted,Card.IsRemembered | Origin$ Exile | Destination$ Library | RandomOrder$ True | LibraryPosition$ -1 | SubAbility$ Sweep\n\
 SVar:Sweep:DB$ Cleanup | ClearRemembered$ True | ClearImprinted$ True\nOracle:After striking, you may cast that card without paying its mana cost.";
const AMBER: &str = "Name:Test Amber Lens\nManaCost:2\nTypes:Artifact\n\
 A:AB$ RollDice | Sides$ 6 | Cost$ T | ResultSubAbilities$ 1-6:Limit | SpellDescription$ Text.\n\
 SVar:Limit:DB$ StoreSVar | SVar$ N | Type$ Number | Expression$ 2 | SubAbility$ Seek\n\
 SVar:Seek:DB$ DigUntil | Valid$ Instant,Sorcery | Defined$ Player.Opponent | ImprintFound$ True | FoundDestination$ Exile | RevealedDestination$ Exile | RememberRevealed$ True | SubAbility$ Mix\n\
 SVar:Mix:DB$ ChangeZoneAll | ChangeType$ Card.IsRemembered+!IsImprinted | Destination$ Library | Origin$ Exile | ForgetChanged$ True | Shuffle$ True | SubAbility$ Offer\n\
 SVar:Offer:DB$ Play | ValidSA$ Instant,Sorcery | Defined$ Imprinted | Amount$ N | Optional$ True | WithoutManaCost$ True | SubAbility$ Clear\n\
 SVar:Clear:DB$ Cleanup | ClearImprinted$ True | ClearRemembered$ True\nSVar:N:Number$0\nOracle:Roll a die to see how many spells you can cast.";
const RIVER: &str = "Name:Test Crystal River\nManaCost:5 U\nTypes:Sorcery\nA:SP$ GainLife | LifeAmount$ 6\nOracle:Text.";
const RIDGE: &str = "Name:Test Crystal Ridge\nManaCost:3 R\nTypes:Instant\nA:SP$ GainLife | LifeAmount$ 4\nOracle:Text.";
const STONE: &str = "Name:Test Crystal Frog\nManaCost:1\nTypes:Creature Frog\nPT:1/1\nOracle:";
const KNIGHT: &str =
    "Name:Test Silver Hero\nManaCost:3\nTypes:Legendary Creature Human Knight\nPT:3/3\nOracle:";
const TWIN: &str = "Name:Test Silver Piece\nManaCost:2\nTypes:Legendary Artifact\nAlternateMode:Modal\nOracle:\n\nALTERNATE\n\nName:Test Silver Path\nManaCost:7\nTypes:Sorcery\nA:SP$ GainLife | LifeAmount$ 7\nOracle:Text.";
const SIDE: &str = "Name:Test Left Lane\nManaCost:3 U\nTypes:Instant\nAlternateMode:Modal\nA:SP$ GainLife | LifeAmount$ 4\nOracle:Text.\n\nALTERNATE\n\nName:Test Right Lane\nManaCost:7\nTypes:Creature Frog\nPT:7/7\nOracle:";
const STOP: &str = "Name:Test Crystal Gate\nManaCost:0\nTypes:Instant\nA:SP$ Counter | ValidTgts$ Card | TargetType$ Spell\nOracle:Text.";

fn scene(script: &str) -> Scenario {
    let mut sc = Scenario::new(
        GameConfig::commander(3),
        forge_test_catalog(
            &[script, RIVER, RIDGE, STONE, KNIGHT, TWIN, SIDE, STOP],
            &[],
        ),
        1205,
    );
    sc.turn(A, Step::PrecombatMain);
    sc
}
fn cast(s: &mut Script, id: ObjectId) {
    s.pick(
        "cast free",
        |_, o| matches!(o,OptionDesc::Card{card} if *card==id),
    );
}
fn offer(s: &Script, n: usize) {
    assert!(
        matches!(s.kind(), ChoiceKind::PlayNow { free: true, .. }),
        "{:?}",
        s.decision()
    );
    assert_eq!(s.options().len(), n);
}
#[test]
fn cr_608_2g_a_foreign_sorcery_can_be_cast_now_or_go_to_the_bottom() {
    for decline in [false, true] {
        let mut sc = scene(AZURE);
        let host = sc.card(A, Battlefield, NAME);
        let bottom = sc.card(B, Library, RED);
        sc.cards(B, Library, &[BLUE, FROG, "Forest"]);
        let mut s = Script::new(sc.build());
        let text = rules_text(s.st.card_def(host)).join(" ");
        assert!(
            text.contains("Target opponent")
                && text.contains("instant or sorcery")
                && text.contains("random order"),
            "{text}"
        );
        s.activate(NAME).target_player(B).pay().pass_all();
        offer(&s, 1);
        assert_eq!(s.st.zones.libraries[1], [bottom]);
        assert_eq!(s.st.zones.exile.len(), 3);
        let card = s.find(B, Exile, BLUE).unwrap();
        let mut saved = Script::new(load_json(&save_json(&s.st)).unwrap());
        for g in [&mut s, &mut saved] {
            if decline {
                g.respond(Response::Pick(vec![]));
            } else {
                cast(g, card);
            }
            assert!(g.st.zones.exile.is_empty());
            assert_eq!(g.st.zones.libraries[1].last(), Some(&bottom));
            assert_eq!(g.count(|e| matches!(e, Event::Shuffled { .. })), 0);
            if decline {
                assert_eq!(g.st.zones.libraries[1].len(), 4);
                assert!(g.st.stack.is_empty());
            } else {
                assert_eq!(g.st.stack.len(), 1);
                g.pass_all();
                assert_eq!(g.st.player(A).life, 46);
                assert!(g.find(B, Graveyard, BLUE).is_some());
            }
        }
        assert_eq!(s.st.state_hash(), saved.st.state_hash());
    }
}

#[test]
fn cr_609_3_exhaustion_puts_every_card_back_without_a_cast() {
    let mut sc = scene(AZURE);
    sc.card(A, Battlefield, NAME);
    sc.cards(C, Library, &["Forest", HERO, FROG]);
    let mut s = Script::new(sc.build());
    s.activate(NAME).target_player(C).pay().pass_all();
    assert_eq!(s.kind(), ChoiceKind::Priority);
    assert_eq!(s.st.zones.libraries[2].len(), 3);
    assert!(s.st.zones.exile.is_empty());
}

#[test]
fn cr_712_8b_the_matched_legendary_card_can_cast_its_costlier_nonlegendary_face() {
    let mut sc = scene(BLACK);
    let lens = sc.card(A, Battlefield, WATCH);
    sc.cards(A, Battlefield, &["Forest"; 4]);
    sc.cards(A, Library, &["Test Silver Piece", HERO, FROG]);
    sc.cards(A, Hand, &[FROG, HERO]);
    sc.card(B, Hand, "Test Crystal Gate");
    let mut s = Script::new(sc.build());
    let text = rules_text(s.st.card_def(lens)).join(" ");
    assert!(
        text.contains("legendary spell from your hand") && text.contains("lesser mana value"),
        "{text}"
    );
    s.cast(FROG).pay().pass_all();
    assert!(s.st.stack.is_empty());
    s.cast(HERO)
        .pay()
        .pass()
        .cast("Test Crystal Gate")
        .target(HERO)
        .pass_all()
        .pass_all();
    offer(&s, 2);
    assert_eq!(s.st.zones.exile.len(), 3);
    s.cast_face("Test Silver Path").pass_all();
    assert_eq!(s.st.player(A).life, 47);
    assert_eq!(s.st.zones.libraries[0].len(), 2);
}

fn combat_offer(script: &str, hit: &str) -> (Script, ObjectId) {
    let mut sc = scene(script);
    let id = sc.card(A, Battlefield, HORSE);
    sc.turn(A, Step::BeginningOfCombat);
    let stay = sc.card(B, Library, BLUE);
    sc.cards(C, Library, &[hit, HERO]);
    let mut s = Script::new(sc.build());
    s.pass_all().pick("attack", |_, o| {
        *o == OptionDesc::Attack {
            attacker: id,
            defender: C,
        }
    });
    for _ in 0..16 {
        if !s.st.stack.is_empty() {
            break;
        }
        match s.kind() {
            ChoiceKind::Priority => s.pass_all(),
            ChoiceKind::DeclareBlockers => s.respond(Response::Pick(vec![])),
            _ => panic!("{:?}", s.decision()),
        };
    }
    s.pass_all();
    (s, stay)
}

#[test]
fn cr_120_9_only_the_damaged_player_exiles_cards() {
    let (mut s, stay) = combat_offer(NIGHT, RED);
    offer(&s, 1);
    let card = s.find(C, Exile, RED).unwrap();
    cast(&mut s, card);
    s.pass_all();
    assert_eq!(s.st.player(A).life, 44);
    assert_eq!(s.st.zones.libraries[1], [stay]);
    assert!(s.find(C, Library, HERO).is_some());
}
#[test]
fn cr_706_3_and_608_2g_roll_sets_the_limit_and_cast_order_is_a_choice() {
    for limit in [1, 2] {
        let mut sc = scene(&AMBER.replace("Expression$ 2", &format!("Expression$ {limit}")));
        let host = sc.card(A, Battlefield, DIE);
        sc.cards(B, Library, &["Island", BLUE]);
        sc.cards(C, Library, &["Swamp", RED, FROG, "Forest"]);
        let mut s = Script::new(sc.build());
        let text = rules_text(s.st.card_def(host)).join(" ");
        assert!(
            text.contains("instant or sorcery")
                && text.contains("shuffles")
                && text.contains("without paying"),
            "{text}"
        );
        s.activate(DIE).pay().pass_all();
        offer(&s, 2);
        assert_eq!(
            s.count(|e| matches!(e, Event::DiceRolled { player: A, .. })),
            1
        );
        for player in [B, C] {
            assert_eq!(
                s.count(|e| matches!(e,Event::Shuffled{player:p} if *p==player)),
                1
            );
        }
        assert_eq!(s.st.zones.exile.len(), 2);
        assert_eq!(s.st.zones.libraries[1].len(), 1);
        assert_eq!(s.st.zones.libraries[2].len(), 3);
        let first = s.find(C, Exile, RED).unwrap();
        let second = s.find(B, Exile, BLUE).unwrap();
        let mut saved = Script::new(load_json(&save_json(&s.st)).unwrap());
        for g in [&mut s, &mut saved] {
            cast(g, first);
            if limit == 1 {
                assert_eq!(g.kind(), ChoiceKind::Priority);
                assert!(g.find(B, Exile, BLUE).is_some());
                g.pass_all();
                assert_eq!(g.st.player(A).life, 44);
            } else {
                offer(g, 1);
                cast(g, second);
                assert_eq!(g.st.stack.len(), 2);
                g.pass_all();
                assert_eq!(g.st.player(A).life, 46);
                g.pass_all();
                assert_eq!(g.st.player(A).life, 50);
            }
        }
        assert_eq!(s.st.state_hash(), saved.st.state_hash());
    }
}

#[test]
fn cr_701_24d_no_match_or_declined_spell_still_shuffles_and_leaves_only_the_match() {
    let mut sc = scene(AMBER);
    sc.card(A, Battlefield, DIE);
    sc.cards(B, Library, &["Mountain", HERO]);
    sc.card(C, Library, RED);
    let mut s = Script::new(sc.build());
    s.activate(DIE).pay().pass_all();
    offer(&s, 1);
    s.respond(Response::Pick(vec![]));
    assert_eq!(s.count(|e| matches!(e, Event::Shuffled { .. })), 2);
    assert_eq!(s.st.zones.libraries[1].len(), 2);
    assert_eq!(s.st.zones.exile.len(), 1);
    assert!(s.find(C, Exile, RED).is_some());
    assert!(!s.can_cast(RED));
}

#[test]
fn cr_601_3e_restrict_a_spell_face_only_when_the_permission_says_so() {
    for spells_only in [false, true] {
        let mut sc = scene(if spells_only { AMBER } else { AZURE });
        sc.card(A, Battlefield, if spells_only { DIE } else { NAME });
        sc.card(B, Library, "Test Left Lane");
        let mut s = Script::new(sc.build());
        if spells_only {
            s.activate(DIE).pay().pass_all();
            offer(&s, 1);
        } else {
            s.activate(NAME).target_player(B).pay().pass_all();
            offer(&s, 2);
            s.cast_face("Test Right Lane").pass_all();
            assert!(s.find(B, Battlefield, "Test Right Lane").is_some());
        }
    }
}

#[test]
fn reject_crossed_references_mismatched_destinations_and_unknown_limits() {
    for bad in [
        AZURE.replace("ValidTgts$ Opponent", "ValidTgts$ Player"),
        AZURE.replace("LibraryPosition$ -1", "LibraryPosition$ 0"),
        AZURE.replace("WithoutManaCost$ True", "WithoutManaCost$ False"),
        BLACK.replace("TriggeredCard$CardManaCost", "TriggeredCard$CardPower"),
        BLACK.replace("nonLand+Legendary", "nonLand"),
        BLACK.replace("wasCastFromYourHandByYou", "wasCastFromYourLibrary"),
        NIGHT.replace(
            "ChangeType$ Card.IsImprinted,Card.IsRemembered",
            "ChangeType$ Card.IsImprinted",
        ),
        NIGHT.replace("TriggeredTarget", "TriggeredSource"),
        AMBER.replace("Amount$ N", "Amount$ Other"),
        AMBER.replace("Expression$ 2", "Expression$ 0"),
        AMBER.replace("1-6:Limit", "1-4:Limit"),
        AMBER.replace("Shuffle$ True", "Shuffle$ False"),
        AMBER.replace("Card.IsRemembered+!IsImprinted", "Card.IsRemembered"),
        AMBER.replace("ValidSA$ Instant,Sorcery", "ValidSA$ Spell"),
        AMBER.replace("ClearImprinted$ True", "ClearImprinted$ False"),
    ] {
        assert!(!forge_test_blockers(&bad).is_empty(), "{bad}");
    }
}
// D-2010. Keep a single list, dropping a card only if it was cast.
fn shared_list() -> String {
    NIGHT.replace("ImprintRevealed","RememberRevealed")
        .replace("ValidZone$ Exile","ValidZone$ Exile | Defined$ Remembered | RememberObjects$ Remembered | ForgetPlayed$ True")
        .replace("Card.IsImprinted,Card.IsRemembered","Card.IsRemembered")
        .replace(" | ClearImprinted$ True","")
}

#[test]
fn cr_400_7_return_only_unplayed_cards_from_the_damaged_players_group() {
    for accept in [false, true] {
        let (mut s, stay) = combat_offer(&shared_list(), "Test Left Lane");
        offer(&s, 2);
        assert_eq!(s.st.zones.exile.len(), 2);
        let mut saved = Script::new(load_json(&save_json(&s.st)).unwrap());
        for g in [&mut s, &mut saved] {
            if accept {
                g.cast_face("Test Right Lane").pay().pass_all();
            } else {
                g.respond(Response::Pick(vec![]));
            }
            assert!(g.st.zones.exile.is_empty());
            assert_eq!(g.st.zones.libraries[1], [stay]);
            assert!(g.find(C, Library, HERO).is_some());
            assert_eq!(g.find(C, Library, "Test Left Lane").is_some(), !accept);
            assert_eq!(g.find(C, Battlefield, "Test Right Lane").is_some(), accept);
        }
        assert_eq!(s.st.state_hash(), saved.st.state_hash());
    }
}
#[test]
fn reject_mixed_memory_missing_cast_cleanup_and_wrong_order() {
    let card = shared_list();
    for bad in [
        card.replace("RememberRevealed", "ImprintRevealed"),
        card.replace("ForgetPlayed$ True", "ForgetPlayed$ False"),
        card.replace("RememberObjects$ Remembered", "RememberObjects$ Imprinted"),
        card.replace(
            "ChangeType$ Card.IsRemembered",
            "ChangeType$ Card.IsImprinted",
        ),
        card.replace("RandomOrder$ True", "RandomOrder$ False"),
        card.replace("ClearRemembered$ True", "ClearRemembered$ False"),
    ] {
        assert!(!forge_test_blockers(&bad).is_empty(), "{bad}");
    }
}
