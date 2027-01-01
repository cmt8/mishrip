//! D-759. See docs/rules-notes/d759-greatest-sacrifice.md.
use card_model::{CounterKind, describe::rules_text};
use engine_core::{
    ChoiceKind, GameConfig, OptionDesc, PlayerId, client::Seat, seat_view, testing::Scenario,
    turn::Step, zones::Zone::*,
};
use harness::{forge_test_blockers, forge_test_catalog, load_json, save_json, script::Script};
const A: PlayerId = PlayerId(0);
const B: PlayerId = PlayerId(1);
const C: PlayerId = PlayerId(2);
const EDGE: &str = "Name:Test Crystal Edge\nManaCost:0\nTypes:Instant\n\
A:SP$ RepeatEach | RepeatPlayers$ Player.Opponent | RepeatSubAbility$ Pick | SubAbility$ Pay | SpellDescription$ Text.\n\
SVar:Pick:DB$ ChooseCard | Defined$ Player.IsRemembered | Choices$ Creature.RememberedPlayerCtrl+cmcEQX,Planeswalker.RememberedPlayerCtrl+cmcEQX | ChoiceTitle$ Pick one. | Mandatory$ True | Reveal$ True | RememberChosen$ True\n\
SVar:Pay:DB$ SacrificeAll | ValidCards$ Card.IsRemembered | SubAbility$ End\n\
SVar:End:DB$ Cleanup | ClearRemembered$ True\n\
SVar:X:Count$Valid Creature.RememberedPlayerCtrl,Planeswalker.RememberedPlayerCtrl$GreatestCardManaCost\nOracle:Text.";
const FOX: &str = "Name:Test Crystal Fox\nManaCost:0\nTypes:Creature Fox\nPT:2/2\nOracle:";
const BEAR: &str = "Name:Test Crystal Bear\nManaCost:2 G\nTypes:Creature Bear\nPT:2/2\nOracle:";
const HERO: &str = "Name:Test Crystal Hero\nManaCost:1 W W\nTypes:Legendary Planeswalker Ajani\nLoyalty:5\nA:AB$ GainLife | Cost$ AddCounter<1/LOYALTY> | Planeswalker$ True | LifeAmount$ 1 | SpellDescription$ Text.\nOracle:Text.";
const TOWER: &str = "Name:Test Crystal Tower\nManaCost:8\nTypes:Artifact\nOracle:";
fn setup() -> Scenario {
    let mut sc = Scenario::new(
        GameConfig::commander(3),
        forge_test_catalog(&[EDGE, FOX, BEAR, HERO, TOWER, CULL, MINUS, SAFE], &[]),
        759,
    );
    sc.turn(B, Step::PrecombatMain);
    for p in [A, B, C] {
        sc.library(p, "Forest", 10);
    }
    sc.card(A, Hand, "Test Crystal Edge");
    sc
}
#[test]
fn opponents_choose_in_order_across_types_then_sacrifice_together() {
    let mut sc = setup();
    let safe = sc.card(A, Battlefield, "Test Crystal Bear");
    let tower = sc.card(B, Battlefield, "Test Crystal Tower");
    let fox = sc.card(B, Battlefield, "Test Crystal Fox");
    let bear = sc.card(B, Battlefield, "Test Crystal Bear");
    let hero = sc.card(B, Battlefield, "Test Crystal Hero");
    sc.counters(hero, CounterKind::LOYALTY, 5);
    let other = sc.card(C, Battlefield, "Test Crystal Fox");
    let high = sc.card(C, Battlefield, "Test Crystal Hero");
    sc.counters(high, CounterKind::LOYALTY, 1);
    let mut s = Script::new(sc.build());
    let text = rules_text(s.st.card_def(s.find(A, Hand, "Test Crystal Edge").unwrap())).join(" ");
    assert!(
        text.contains("greatest mana value") && text.contains("planeswalker"),
        "{text}"
    );
    s.pass().pass().cast("Test Crystal Edge").pass_all();
    assert_eq!((s.kind(), s.who()), (ChoiceKind::Sacrifice, B));
    assert_eq!(
        s.options(),
        &[
            OptionDesc::Card { card: bear },
            OptionDesc::Card { card: hero }
        ]
    );
    s.pick("bear", |_, o| *o == OptionDesc::Card { card: bear });
    assert_eq!(s.who(), C);
    assert_eq!(s.options(), &[OptionDesc::Card { card: high }]);
    assert_eq!(
        seat_view(&s.st, Seat::Spectator).public_choices,
        [(B, vec![bear])]
    );
    assert!(s.st.still_there(bear) && s.st.still_there(high));
    let mark = s.events.len();
    let mut saved = Script::new(load_json(&save_json(&s.st)).unwrap());
    for g in [&mut s, &mut saved] {
        g.pick("hero", |_, o| *o == OptionDesc::Card { card: high });
        assert!(!g.st.still_there(bear) && !g.st.still_there(high));
        for id in [hero, other, tower, fox, safe] {
            assert!(g.st.still_there(id));
        }
        assert!(seat_view(&g.st, Seat::Spectator).public_choices.is_empty());
    }
    assert_eq!(&s.events[mark..], saved.events);
    assert_eq!(s.st.state_hash(), saved.st.state_hash());
}
#[test]
fn an_empty_set_skips_one_player_and_zero_is_a_valid_maximum() {
    let mut sc = setup();
    sc.card(B, Battlefield, "Test Crystal Tower");
    let foxes = sc.cards(C, Battlefield, &["Test Crystal Fox", "Test Crystal Fox"]);
    let mut s = Script::new(sc.build());
    s.pass().pass().cast("Test Crystal Edge").pass_all();
    assert_eq!(s.who(), C);
    assert_eq!(s.options().len(), 2);
    s.pick("fox", |_, o| *o == OptionDesc::Card { card: foxes[1] });
    assert!(s.st.still_there(foxes[0]) && !s.st.still_there(foxes[1]));
}
#[test]
fn reject_a_different_comparison_set_or_nonmandatory_payment() {
    for text in [
        EDGE.replace("GreatestCardManaCost", "GreatestPower"),
        EDGE.replace(",Planeswalker.RememberedPlayerCtrl$Greatest", "$Greatest"),
        EDGE.replace("Mandatory$ True", "Mandatory$ False"),
        EDGE.replace("ClearRemembered$ True", "ClearRemembered$ False"),
    ] {
        assert!(!forge_test_blockers(&text).is_empty(), "{text}");
    }
}

// D-673. The strongest creature is determined within each opponent's
// group after the earlier damage instruction.
const CULL:&str="Name:Test Shattered Prism
ManaCost:0
Types:Instant
A:SP$ DealDamage | Defined$ Player.Opponent | NumDmg$ 3 | SubAbility$ Each | SpellDescription$ Text.
SVar:Each:DB$ RepeatEach | RepeatPlayers$ Player.Opponent | RepeatSubAbility$ Pick | SubAbility$ Pay
SVar:Pick:DB$ ChooseCard | Defined$ Player.IsRemembered | Choices$ Creature.greatestPowerControlledByRemembered | ChoiceTitle$ Choose one | Mandatory$ True | Reveal$ True | RememberChosen$ True
SVar:Pay:DB$ SacrificeAll | ValidCards$ Card.IsRemembered | SubAbility$ Done
SVar:Done:DB$ Cleanup | ClearRemembered$ True
Oracle:Text.";
const MINUS: &str = "Name:Test Wind Shard
ManaCost:8
Types:Creature Elemental
PT:-2/4
Oracle:";
const SAFE: &str = "Name:Test Crystal Watcher
ManaCost:1
Types:Creature Eye
PT:5/3
S:Mode$ CantSacrifice | ValidCard$ Card.Self | Description$ Text.
Oracle:Text.";
#[test]
fn cr_107_1b_signed_power_ties_and_earlier_damage() {
    let mut sc = setup();
    let spell = sc.card(A, Hand, "Test Shattered Prism");
    let ours = sc.card(A, Battlefield, "Test Crystal Fox");
    let pair = sc.cards(B, Battlefield, &["Test Crystal Bear", "Test Crystal Fox"]);
    let low = sc.card(B, Battlefield, "Test Wind Shard");
    let negative = sc.card(C, Battlefield, "Test Wind Shard");
    let mut s = Script::new(sc.build());
    let words = rules_text(s.st.card_def(spell)).join(" ");
    assert!(words.contains("greatest power"), "{words}");
    s.pass()
        .pass()
        .cast("Test Shattered Prism")
        .pay()
        .pass_all();
    assert_eq!([A, B, C].map(|p| s.st.player(p).life), [40, 37, 37]);
    assert_eq!(s.who(), B);
    assert_eq!(
        s.options(),
        [
            OptionDesc::Card { card: pair[0] },
            OptionDesc::Card { card: pair[1] }
        ]
    );
    s.pick("fox", |_, o| *o == OptionDesc::Card { card: pair[1] });
    assert_eq!(
        seat_view(&s.st, Seat::Spectator).public_choices,
        [(B, vec![pair[1]])]
    );
    assert!(s.st.still_there(pair[1]));
    let mut loaded = Script::new(load_json(&save_json(&s.st)).unwrap());
    for g in [&mut s, &mut loaded] {
        assert_eq!(g.who(), C);
        g.pick("only creature", |_, o| {
            *o == OptionDesc::Card { card: negative }
        });
        for id in [negative, pair[1]] {
            assert!(!g.st.still_there(id));
        }
        for id in [low, ours, pair[0]] {
            assert!(g.st.still_there(id));
        }
    }
    assert_eq!(s.st.state_hash(), loaded.st.state_hash());
}
#[test]
fn cr_701_21_a_prohibition_does_not_lower_the_maximum() {
    let mut sc = setup();
    sc.card(A, Hand, "Test Shattered Prism");
    let ids = sc.cards(
        B,
        Battlefield,
        &["Test Crystal Watcher", "Test Crystal Bear"],
    );
    let mut s = Script::new(sc.build());
    s.pass()
        .pass()
        .cast("Test Shattered Prism")
        .pay()
        .pass_all();
    assert_eq!(s.kind(), ChoiceKind::Priority);
    assert!(ids.iter().all(|&id| s.st.still_there(id)));
}
#[test]
fn reject_mismatched_power_choices_or_consequences() {
    for bad in [
        CULL.replace("Player.IsRemembered", "You"),
        CULL.replace("DB$ SacrificeAll", "DB$ DestroyAll"),
        CULL.replace("Card.IsRemembered", "Card.Other"),
        CULL.replace("Mandatory$ True", "Mandatory$ False"),
        CULL.replace("True | RememberChosen", "False | RememberChosen"),
    ] {
        assert!(!forge_test_blockers(&bad).is_empty(), "{bad}");
    }
}

// D-1319. Eligibility comes from life lost this turn, not the current total.
const JUDGE: &str = "Name:Test Crystal Judge\nManaCost:2\nTypes:Creature Wizard\nPT:1/1\n\
A:AB$ RepeatEach | Cost$ 1 T Sac<1/CARDNAME> | RepeatPlayers$ Opponent.LostLifeThisTurn | RepeatSubAbility$ Pick | SubAbility$ Pay | SpellDescription$ Text.\n\
SVar:Pick:DB$ ChooseCard | Defined$ Player.IsRemembered | Choices$ Creature.greatestPowerControlledByRemembered | Mandatory$ True | Reveal$ True | RememberChosen$ True\n\
SVar:Pay:DB$ SacrificeAll | ValidCards$ Card.IsRemembered | SubAbility$ Done\n\
SVar:Done:DB$ Cleanup | ClearRemembered$ True | ClearChosenCard$ True\nOracle:Text.";
const TAX: &str = "Name:Test Light Tax\nManaCost:0\nTypes:Instant\nA:SP$ LoseLife | ValidTgts$ Player | LifeAmount$ 1 | SpellDescription$ Text.\nOracle:Text.";
const REFUND: &str = "Name:Test Tax Refund\nManaCost:0\nTypes:Instant\nA:SP$ GainLife | ValidTgts$ Player | LifeAmount$ 1 | SpellDescription$ Text.\nOracle:Text.";
#[test]
fn loss_and_recovery_before_resolution_still_count_for_the_affected_opponent_only() {
    let mut sc = Scenario::new(
        GameConfig::commander(3),
        forge_test_catalog(&[JUDGE, FOX, BEAR, MINUS, TAX, REFUND], &[]),
        1319,
    );
    sc.turn(B, Step::PrecombatMain);
    let judge = sc.card(A, Battlefield, "Test Crystal Judge");
    sc.card(A, Battlefield, "Forest");
    let ours = sc.card(A, Battlefield, "Test Crystal Bear");
    sc.cards(
        A,
        Hand,
        &["Test Light Tax", "Test Light Tax", "Test Tax Refund"],
    );
    let pair = sc.cards(B, Battlefield, &["Test Crystal Bear", "Test Crystal Fox"]);
    let low = sc.card(B, Battlefield, "Test Wind Shard");
    let unaffected = sc.card(C, Battlefield, "Test Crystal Bear");
    sc.life(C, 9);
    let mut s = Script::new(sc.build());
    s.pass().pass().activate("Test Crystal Judge").pay();
    assert!(!s.st.still_there(judge));
    for (name, p) in [
        ("Test Light Tax", A),
        ("Test Light Tax", B),
        ("Test Tax Refund", B),
    ] {
        for _ in 0..3 {
            if s.who() == A {
                break;
            }
            s.pass();
        }
        s.cast(name).target_player(p).pass_all();
    }
    assert_eq!(s.st.player(B).life, 40);
    s.pass_all();
    assert_eq!(s.who(), B);
    assert_eq!(s.options().len(), 2);
    s.pick("fox", |_, o| *o == OptionDesc::Card { card: pair[1] });
    assert!(!s.st.still_there(pair[1]));
    for id in [ours, low, unaffected, pair[0]] {
        assert!(s.st.still_there(id));
    }
    assert!(s.st.stack.is_empty());
}
#[test]
fn a_different_player_condition_cannot_silently_be_ignored() {
    for bad in [
        JUDGE.replace("LostLifeThisTurn", "GainedLifeThisTurn"),
        JUDGE.replace("Opponent.", "Player."),
        JUDGE.replace("Mandatory$ True", "Mandatory$ False"),
    ] {
        assert!(!forge_test_blockers(&bad).is_empty());
    }
}
// D-1682. Isolate the sacrifice batch from the choices and entry.
const HARVEST: &str = "Name:Test Opal Harvester
ManaCost:0
Types:Creature Wizard
PT:1/4
K:Madness:G PayLife<3>
K:Cycling:0
T:Mode$ ChangesZone | Destination$ Battlefield | ValidCard$ Card.Self | Execute$ Each | TriggerDescription$ Text.
SVar:Each:DB$ RepeatEach | RepeatSubAbility$ Pick | RepeatPlayers$ Player.Opponent | SubAbility$ Pay
SVar:Pick:DB$ ChooseCard | Choices$ Creature.greatestPowerControlledByRemembered | Mandatory$ True | Reveal$ True | Defined$ Player.IsRemembered | ImprintChosen$ True
SVar:Pay:DB$ SacrificeAll | RememberSacrificed$ True | ValidCards$ Card.IsImprinted | SubAbility$ Restore
SVar:Restore:DB$ GainLife | LifeAmount$ High | Defined$ You | SubAbility$ Clean
SVar:High:RememberedLKI$GreatestCardPower
SVar:Clean:DB$ Cleanup | ClearImprinted$ True | ClearChosenCard$ True | ClearRemembered$ True
Oracle:Text.";
const SIEVE:&str = "Name:Test Opal Sieve
ManaCost:3
Types:Artifact
R:Event$ Moved | ActiveZones$ Battlefield | Origin$ Battlefield | Destination$ Graveyard | ValidLKI$ Creature | ReplaceWith$ Apart | Description$ Text.
SVar:Apart:DB$ ChangeZone | Hidden$ True | Origin$ All | Destination$ Exile | Defined$ ReplacedCard
Oracle:Text.";

fn harvest() -> Scenario {
    let mut sc = Scenario::new(
        GameConfig::commander(3),
        forge_test_catalog(&[FOX, BEAR, MINUS, SAFE, HARVEST, SIEVE], &[]),
        1682,
    );
    sc.turn(A, Step::PrecombatMain);
    sc.card(A, Hand, "Test Opal Harvester");
    sc.library(A, "Forest", 4);
    sc
}

#[test]
fn madness_and_exile_still_use_the_greatest_single_power_as_sacrificed() {
    let mut sc = harvest();
    sc.card(A, Battlefield, "Forest");
    sc.card(A, Battlefield, "Test Opal Sieve");
    let b = sc.card(B, Battlefield, "Test Crystal Fox");
    sc.counters(b, CounterKind::PlusOne, 5);
    let cs = sc.cards(C, Battlefield, &["Test Crystal Bear", "Test Crystal Fox"]);
    let mut s = Script::new(sc.build());
    let words =
        rules_text(s.st.card_def(s.find(A, Hand, "Test Opal Harvester").unwrap())).join(" ");
    assert!(
        words.contains("each opponent sacrifices")
            && words.contains("greatest power among creatures sacrificed this way"),
        "{words}"
    );
    s.activate("Test Opal Harvester").pay().pass_all();
    s.respond(engine_core::Response::Pick(vec![0])).pay();
    assert_eq!(s.st.player(A).life, 37);
    s.pass_all().pass_all();
    assert_eq!((s.kind(), s.who()), (ChoiceKind::Sacrifice, B));
    s.pick("large fox", |_, o| *o == OptionDesc::Card { card: b });
    assert_eq!(s.who(), C);
    assert_eq!(s.options().len(), 2);
    assert!(s.st.still_there(b));
    let mut saved = Script::new(load_json(&save_json(&s.st)).unwrap());
    for g in [&mut s, &mut saved] {
        g.pick("bear", |_, o| *o == OptionDesc::Card { card: cs[0] });
        assert!(g.st.still_there(cs[1]));
        assert!(g.find(B, Exile, "Test Crystal Fox").is_some());
        assert!(g.find(C, Exile, "Test Crystal Bear").is_some());
        assert_eq!(g.st.player(A).life, 44);
    }
    assert_eq!(s.st.state_hash(), saved.st.state_hash());
}

#[test]
fn no_gain_for_prohibited_or_negative_power_sacrifices() {
    for negative in [true, false] {
        let mut sc = harvest();
        let safe = sc.card(B, Battlefield, "Test Crystal Watcher");
        let low = sc.card(B, Battlefield, "Test Crystal Fox");
        let loss = negative.then(|| sc.card(C, Battlefield, "Test Wind Shard"));
        let mut s = Script::new(sc.build());
        s.cast("Test Opal Harvester").pass_all().pass_all();
        if let Some(card) = loss {
            s.pick("negative", |_, o| *o == OptionDesc::Card { card });
            assert!(!s.st.still_there(card));
        }
        assert!(s.st.still_there(safe) && s.st.still_there(low));
        assert_eq!(s.kind(), ChoiceKind::Priority);
        assert_eq!(s.st.player(A).life, 40);
    }
}

#[test]
fn require_the_same_choices_sacrifices_measure_and_recipient() {
    for bad in [
        HARVEST.replace("ImprintChosen", "RememberChosen"),
        HARVEST.replace("Card.IsImprinted", "Card.IsRemembered"),
        HARVEST.replace("RememberSacrificed$ True", "RememberSacrificed$ False"),
        HARVEST.replace("GreatestCardPower", "CardPower"),
        HARVEST.replace("Defined$ You", "Defined$ Player.Opponent"),
        HARVEST.replace("ClearImprinted$ True", "ClearImprinted$ False"),
    ] {
        assert!(!forge_test_blockers(&bad).is_empty(), "{bad}");
    }
}

// D-2488. CR 202.3, 608.2b-d, 700.2 and 701.21a.
const SHARD:&str="Name:Test Crystal Shard
ManaCost:0
Types:Instant
A:SP$ Charm | Choices$ Break,See,Sweep
SVar:Break:DB$ Sacrifice | ValidTgts$ Opponent | SacValid$ Creature.cmcEQX,Planeswalker.cmcEQX | SacMessage$ Choose one
SVar:X:Count$Valid Creature.TargetedPlayerCtrl,Planeswalker.TargetedPlayerCtrl$GreatestCardManaCost
SVar:See:DB$ Dig | Defined$ You | DigNum$ 3 | ChangeNum$ All | DestinationZone$ Exile | RememberChanged$ True | SubAbility$ Allow
SVar:Allow:DB$ Effect | RememberObjects$ RememberedCard | StaticAbilities$ Grant | SubAbility$ Clear | ForgetOnMoved$ Exile | Duration$ UntilYourNextEndStep
SVar:Grant:Mode$ Continuous | MayPlay$ True | Affected$ Card.IsRemembered | AffectedZone$ Exile
SVar:Sweep:DB$ ChangeZoneAll | Origin$ Graveyard | Destination$ Exile | ValidTgts$ Player | ChangeType$ Card
SVar:Clear:DB$ Cleanup | ClearRemembered$ True
Oracle:Choose one. Until your next end step, you may play those cards.";
const FEE:&str="Name:Test Crystal Fee
ManaCost:0
Types:Instant
A:SP$ Sacrifice | ValidTgts$ Opponent | SacValid$ Creature.cmcEQX,Planeswalker.cmcEQX | SubAbility$ Heal | SpellDescription$ Text.
SVar:Heal:DB$ GainLife | Defined$ You | LifeAmount$ 3
SVar:X:Count$Valid Creature.TargetedPlayerCtrl,Planeswalker.TargetedPlayerCtrl$GreatestCardManaCost
Oracle:Text.";
const KILL: &str = "Name:Test Crystal Chill\nManaCost:0\nTypes:Instant\nA:SP$ Destroy | ValidTgts$ Creature | SpellDescription$ Text.\nOracle:Text.";

fn targeted_scene() -> Scenario {
    let mut sc = Scenario::new(
        GameConfig::commander(3),
        forge_test_catalog(
            &[SHARD, FEE, KILL, FOX, BEAR, HERO, TOWER, MINUS, SAFE],
            &[],
        ),
        2488,
    );
    sc.turn(A, Step::PostcombatMain);
    for p in [A, B, C] {
        sc.library(p, "Forest", 7);
    }
    sc.card(A, Hand, "Test Crystal Shard");
    sc
}

#[test]
fn the_targeted_opponent_chooses_among_current_ties_across_both_types() {
    let mut sc = targeted_scene();
    let bear = sc.card(B, Battlefield, "Test Crystal Bear");
    let hero = sc.card(B, Battlefield, "Test Crystal Hero");
    sc.counters(hero, CounterKind::LOYALTY, 5);
    let high = sc.card(B, Battlefield, "Test Wind Shard");
    let tower = sc.card(B, Battlefield, "Test Crystal Tower");
    let rival = sc.card(C, Battlefield, "Test Wind Shard");
    sc.card(A, Hand, "Test Crystal Chill");
    let mut s = Script::new(sc.build());
    s.cast("Test Crystal Shard").mode(0);
    assert_eq!(s.options().len(), 2);
    s.target_player(B)
        .cast("Test Crystal Chill")
        .target_object(high)
        .pass_all()
        .pass_all();
    assert_eq!((s.kind(), s.who()), (ChoiceKind::Sacrifice, B));
    assert_eq!(
        s.options(),
        [
            OptionDesc::Card { card: bear },
            OptionDesc::Card { card: hero }
        ]
    );
    s.st = load_json(&save_json(&s.st)).unwrap();
    s.pick("walker", |_, o| *o == OptionDesc::Card { card: hero });
    assert!(s.find(B, Graveyard, "Test Crystal Hero").is_some());
    for id in [bear, tower, rival] {
        assert!(s.st.still_there(id));
    }
}

#[test]
fn no_legal_maximum_still_allows_a_following_gain() {
    let mut sc = targeted_scene();
    let high = sc.card(B, Battlefield, "Test Crystal Watcher");
    let low = sc.card(B, Battlefield, "Test Crystal Fox");
    sc.card(A, Hand, "Test Crystal Fee");
    let mut s = Script::new(sc.build());
    s.cast("Test Crystal Fee").target_player(B).pass_all();
    assert_eq!(s.st.player(A).life, 43);
    assert!(s.st.still_there(low) && s.st.still_there(high));
}

#[test]
fn the_exile_modes_keep_their_own_targets_and_permission_duration() {
    let mut sc = targeted_scene();
    sc.card(A, Library, "Test Crystal Fee");
    sc.card(A, Hand, "Test Crystal Shard");
    sc.card(B, Graveyard, "Test Crystal Fox");
    sc.card(C, Graveyard, "Test Crystal Bear");
    let mut s = Script::new(sc.build());
    s.cast("Test Crystal Shard").mode(1).pass_all();
    assert_eq!(s.st.zones.exile.len(), 3);
    assert!(s.can_cast("Test Crystal Fee"));
    s.cast("Test Crystal Shard")
        .mode(2)
        .target_player(C)
        .pass_all();
    assert!(s.find(C, Exile, "Test Crystal Bear").is_some());
    assert!(s.find(B, Graveyard, "Test Crystal Fox").is_some());
    assert!(s.can_cast("Test Crystal Fee"));
    s.pass_all();
    assert_eq!(s.st.turn.step, Step::End);
    assert!(!s.can_cast("Test Crystal Fee"));
}

#[test]
fn mixed_filters_and_quantities_stay_blocked() {
    for bad in [
        FEE.replace("TargetedPlayerCtrl", "YouCtrl"),
        FEE.replace(
            "Planeswalker.TargetedPlayerCtrl",
            "Artifact.TargetedPlayerCtrl",
        ),
        FEE.replace("Planeswalker.cmcEQX", "Planeswalker"),
        FEE.replace("ValidTgts$ Opponent", "ValidTgts$ Opponent | Amount$ 2"),
        FEE.replace("GreatestCardManaCost", "GreatestPower"),
    ] {
        assert!(!forge_test_blockers(&bad).is_empty(), "{bad}");
    }
}
