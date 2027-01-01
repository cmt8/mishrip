//! D-250. Reviewed field corrections to discrepant scripts. See SCRIPT_DIFFERS
//! in translate.rs for what is wrong with each input. No rules or engine
//! behavior is selected by card name. A changed file or changed Oracle text
//! needs a fresh review, even if the erroneous field still looks the same.

use super::Face;

/// FNV-1a on UTF-8 bytes, as in engine-core's stable hasher. For spotting
/// revisions of the pinned data, not authentication.
fn fingerprint(s: &str) -> u64 {
    s.bytes().fold(0xcbf2_9ce4_8422_2325, |h, b| {
        (h ^ u64::from(b)).wrapping_mul(0x0100_0000_01b3)
    })
}

struct Correction {
    name: &'static str,
    source: u64,
    wording: u64,
    count: usize,
    before: &'static str,
    after: &'static str,
    /// Each linked field must match the same pinned script once.
    linked: [Option<(&'static str, &'static str)>; 3],
}

const fn field(
    name: &'static str,
    source: u64,
    wording: u64,
    count: usize,
    before: &'static str,
    after: &'static str,
) -> Correction {
    Correction {
        name,
        source,
        wording,
        count,
        before,
        after,
        linked: [None; 3],
    }
}

impl Correction {
    const fn with_link(mut self, before: &'static str, after: &'static str) -> Self {
        let mut index = 0;
        while self.linked[index].is_some() {
            index += 1;
        }
        self.linked[index] = Some((before, after));
        self
    }
    fn apply(&self, text: &str, oracle: &str) -> Option<Face> {
        if fingerprint(text) != self.source
            || fingerprint(oracle) != self.wording
            || text.matches(self.before).count() != self.count
        {
            return None;
        }
        let mut corrected = text.replace(self.before, self.after);
        for (before, after) in self.linked.into_iter().flatten() {
            if text.matches(before).count() != 1 || corrected.matches(before).count() != 1 {
                return None;
            }
            corrected = corrected.replacen(before, after, 1);
        }
        let mut script = super::parse(&corrected).ok()?;
        let (index, words) = match (script.alternate_mode.as_deref(), script.faces.as_slice()) {
            (None, [_]) if !oracle.contains('\0') => (0, oracle),
            (Some("DoubleFaced"), [front, back]) if front.name != back.name => {
                // D-1365, D-1249. Independently pin each correction
                // to the original pair. Never change the other face.
                let i = usize::from(back.name == self.name);
                let original = super::parse(text).ok()?;
                if original.alternate_mode != script.alternate_mode
                    || original.faces.len() != 2
                    || original.faces[1 - i] != script.faces[1 - i]
                    || original.faces[i].name != self.name
                {
                    return None;
                }
                let (front, back) = oracle.split_once('\0')?;
                if back.contains('\0') {
                    return None;
                }
                (i, [front, back][i])
            }
            _ => return None,
        };
        let mut face = script.faces.remove(index);
        if face.name != self.name {
            return None;
        }
        // Oracle guards read the escaped, single-line notation used by Forge.
        face.oracle = Some(words.replace('\n', "\\n"));
        Some(face)
    }
}

/// D-1365. Pair both independent wordings in face order. A NUL
/// separator cannot be confused with a line break within one face.
pub(super) fn wording(card: &crate::scryfall::ScryfallCard) -> Option<std::borrow::Cow<'_, str>> {
    use std::borrow::Cow;
    if let [front, back] = card.card_faces.as_slice()
        && card.layout == "transform"
    {
        let (front, back) = (front.oracle_text.as_deref()?, back.oracle_text.as_deref()?);
        if front.contains('\0') || back.contains('\0') {
            return None;
        }
        Some(Cow::Owned(format!("{front}\0{back}")))
    } else {
        card.oracle_text.as_deref().map(Cow::Borrowed)
    }
}

pub(super) fn correct(name: &str, text: &str, oracle: &str) -> Option<Face> {
    CORRECTIONS
        .iter()
        .find(|c| c.name == name)?
        .apply(text, oracle)
}

// D-1365. These chapter returns use the resolving ability's controller.
const fn saga_return(name: &'static str, source: u64, wording: u64) -> Correction {
    field(
        name,
        source,
        wording,
        1,
        "Defined$ Remembered | Origin$ Exile | Destination$ Battlefield | SubAbility$ DBCleanup",
        "Defined$ Remembered | Origin$ Exile | Destination$ Battlefield | GainControl$ True | SubAbility$ DBCleanup",
    )
}

// D-2124. The subtype includes noncreature permanents. The
// chapter's controller performs the return regardless of ownership.
const fn transformed_chapter(name: &'static str, source: u64, wording: u64) -> Correction {
    field(name,source,wording,1,
        "Defined$ Remembered | Origin$ Exile | Destination$ Battlefield | Transformed$ True | SubAbility$ DBCleanup",
        "Defined$ Remembered | Origin$ Exile | Destination$ Battlefield | Transformed$ True | GainControl$ True | SubAbility$ DBCleanup")
    .with_link("DB$ DestroyAll | ValidCards$ Creature.Wall","DB$ DestroyAll | ValidCards$ Wall")
    .with_link("PumpKeywords$ Haste", "PumpKeywords$ Haste | PumpDuration$ EOT")
    .with_link("Types$ Creature,Artifact,Wall", "Types$ Creature,Artifact,Wall | RemoveCreatureTypes$ True")
}

// Pinned script, pinned Oracle text, count and exact field substitution.
// The sole repeated field corrects both parts of an enters-or-attacks trigger.
const CORRECTIONS: &[Correction] = &[
    // D-2343. Keep the revealed creature in its library until
    // after both life instructions, then take that same card.
    field(
        "Sapling of Colfenor",
        0x2c32_92fb_852a_8ab8,
        0x2035_7772_5c3d_f4a4,
        1,
        "DestinationZone$ Hand | RememberChanged$ True",
        "DestinationZone$ Library | LibraryPosition$ 0 | RememberChanged$ True",
    ).with_link(
        "SubAbility$ DBCleanup",
        "SubAbility$ DBTake\nSVar:DBTake:DB$ ChangeZone | Defined$ Remembered | Origin$ Library | Destination$ Hand | SubAbility$ DBCleanup",
    ),
    // D-2240. The proposed spell must be strictly cheaper.
    field(
        "Solstice Revelations",
        0x2745_b2f3_a881_d73c,
        0x2bff_4322_df54_d94c,
        1,
        "ValidSA$ Spell.cmcLEX",
        "ValidSA$ Spell.cmcLTX",
    ),
    // D-1544. A private look precedes an attack on a specified player.
    field("Owlbear Cub",0x01db_46b5_e21a_ec84,0x726f_ba12_a0eb_f5aa,1,"Reveal$ True","Reveal$ False"),
    field(
        "Scion of the Ur-Dragon",
        0x9fca_2189_484e_9381,
        0xf897_6e91_a20d_90fb,
        1,
        "ChangeType$ Dragon |",
        "ChangeType$ Permanent.Dragon |",
    ),
    // D-2032. An unqualified affected zone includes every player.
    field(
        "Banon, the Returners' Leader",
        0x2bc9_04e7_8511_d943,
        0xaff8_4303_c4a1_1f08,
        1,
        "Affected$ Creature.nonLand+",
        "Affected$ Creature.YouOwn+nonLand+",
    ),
    field(
        "Fungal Fortitude",
        0x1588_f30c_aadc_f66b,
        0x1c46_28b4_464a_4f47,
        1,
        " | TriggerController$ TriggeredCardController",
        "",
    ),
    // D-2145. Only the controller's end step.
    field(
        "Kaito Shizuki",
        0xb52c_55bb_a6e9_d61d,
        0x1637_6670_93c7_79c2,
        1,
        "Phase$ End of Turn | TriggerZones$ Battlefield",
        "Phase$ End of Turn | ValidPlayer$ You | TriggerZones$ Battlefield",
    ),
    transformed_chapter("Welcome to . . .",0xbacb_7f60_b45f_aafc,0x96ff_b704_e5a2_d1ba),
    // D-1516. The token enters during resolution of the trigger.
    field(
        "Osgood, Operation Double",
        0x888c_4084_9f76_8be0,
        0xf537_87f6_7b1c_fcf3,
        1,
        "DB$ CopySpellAbility | Defined$ TriggeredSpellAbility | NonLegendary$ True",
        "DB$ CopyPermanent | Defined$ TriggeredSpellAbility | NonLegendary$ True",
    ),
    // D-1515. Include zero among the legal removal amounts.
    field("Hex Parasite",0x839d_f149_c8d4_bf80,0x97e1_847f_f86d_51fb,1,
        "CounterType$ Any | CounterNum$ X | RememberRemoved$ True",
        "CounterType$ Any | CounterNum$ X | UpTo$ True | RememberRemoved$ True"),
    // D-1730. Each face is reviewed against the same original pair.
    field(
        "Elbrus, the Binding Blade",
        0xcced_f368_59df_74ac,
        0xa0aa_5b4e_e389_3c62,
        1,
        "DB$ SetState",
        "DB$ Unattach | Defined$ Self | SubAbility$ TurnOver\nSVar:TurnOver:DB$ SetState",
    ),
    field(
        "Withengar Unbound",
        0xcced_f368_59df_74ac,
        0xa0aa_5b4e_e389_3c62,
        1,
        "Mode$ LosesGame",
        "Mode$ LosesGame | TriggerZones$ Battlefield",
    ),
    // D-1715. Draw before life gain. Reverse only the two links.
    field(
        "Bounty Board",
        0xb939_9103_307c_26e6,
        0xfc99_7d1c_079b_ddf7,
        1,
        "Execute$ TrigGainLife",
        "Execute$ DBDraw",
    ).with_link(
        " | SubAbility$ DBDraw\nSVar:DBDraw:DB$ Draw",
        "\nSVar:DBDraw:DB$ Draw | SubAbility$ TrigGainLife",
    ),
    // D-1701. CR 615.5, 615.12. Put counters on the damage
    // recipient even if this prevention can't stop the damage.
    field(
        "Gatta and Luzzu",
        0x3184_8b20_b79e_f9dd,
        0x1fee_0e5a_9238_8209,
        1,
        "Prevent$ True",
        "PreventionEffect$ True | AlwaysReplace$ True",
    ),
    // D-1697. The comparison concerns an individual opponent.
    field(
        "Gift of Estates",
        0x0be4_a052_6727_06c1,
        0x0e9f_c0f8_d49b_f81e,
        1,
        "Count$Valid Land.OppCtrl",
        "PlayerCountOpponents$HighestValid Land.YouCtrl",
    ),
    // D-1335. Only the targeting trigger cares who controls the creature.
    field(
        "Shay Cormac",
        0x1cea_a178_9374_eaa0,
        0x23a0_66dc_eaab_423c,
        1,
        "ValidCard$ Creature.OppCtrl+counters_GE1_BOUNTY",
        "ValidCard$ Creature.counters_GE1_BOUNTY",
    ),
    // D-1320. The compiler checks the entire exchange and uses an
    // actual sacrifice instead of the script's negative sentinel.
    field(
        "Transmute Artifact",
        0xfefb_e533_cade_ec26,
        0x53c6_609e_3c9a_0b4a,
        1,
        "# Everything working but when no artifact is sacrificed SackedCMC to be overridden to see if a sacrifice actually happened",
        "",
    ),
    // D-1783. Choose the damage recipient after the random opponent.
    field(
        "Vial Smasher the Fierce",
        0xfbc8_3fac_11b6_de5c,
        0x9e27_f933_17ad_d01f,
        1,
        "DB$ DealDamage | Defined$ ChosenPlayer |",
        "DB$ DealDamage | PlayerChoices$ ChosenPlayer | CardChoices$ Planeswalker.ControlledBy ChosenPlayer |",
    ),
    // D-1764. Restrict the copy to spells even on a land-backed card.
    field(
        "Narset, Enlightened Exile",
        0x7873_f5fd_9def_a885,
        0xd370_076d_c772_7fdc,
        1,
        "CopyCard$ True | Controller$ You |",
        "CopyCard$ True | Controller$ You | ValidSA$ Spell |",
    ),
    // D-1468. An end-step trigger of the transformed permanent.
    field(
        "Caetus, Sea Tyrant of Segovia",
        0x0bcb_b669_d2bf_8672,
        0x8d5f_f1b9_15bf_f640,
        1,
        "Execute$ TrigUntap | ValidPlayer$ You",
        "Execute$ TrigUntap | ValidPlayer$ You | TriggerZones$ Battlefield",
    ).with_link("ValidTgts$ Creature.YouCtrl", "ValidTgts$ Creature"),
    // D-1759. The targeted graveyard exile does not shuffle a library.
    field(
        "Nihil Spellbomb",
        0x7e03_b172_3d17_1741,
        0xb376_0fb5_de77_ab4c,
        1,
        "ChangeType$ Card | Shuffle$ True |",
        "ChangeType$ Card |",
    ),
    // D-1753. The cap must include cards milled into exile.
    field(
        "Rampant Frogantua",
        0x4fdc_b332_2bc7_12fe,
        0xd202_2a67_5f30_dace,
        1,
        "SVar:Z:Count$ValidGraveyard Land.YouOwn+IsRemembered",
        "SVar:Z:Count$RememberedSize",
    ),
    // D-1752. The exclusions leave legal nonpermanent objects eligible.
    field(
        "Chef's Kiss",
        0xbf28_3ee8_224b_5fb4,
        0xd6c0_2e88_56f5_8dcf,
        1,
        "RandomTargetRestriction$ Player.Other,Permanent.YouDontCtrl |",
        "RandomTargetRestriction$ Player.Other,Permanent.YouDontCtrl,Card.!inRealZoneBattlefield |",
    ),
    // D-1428. Include the source unconditionally. Only the
    // remaining members must be creatures under your control.
    field(
        "Haunted One",
        0x00bc_cd3a_0914_cb26,
        0x6386_d552_2833_28de,
        1,
        "ValidCards$ Card.sharesCreatureTypeWith+YouCtrl |",
        "ValidCards$ Card.Self,Creature.sharesCreatureTypeWith+Other+YouCtrl |",
    ),
    // D-1392. A copy may be controlled by the defending player.
    field(
        "Clavileño, First of the Blessed",
        0x1b4a_f613_ec3f_38ab,
        0x6776_3b7d_36ed_14f5,
        1,
        "ValidTgts$ Creature.Vampire+YouCtrl+attacking+nonDemon |",
        "ValidTgts$ Creature.Vampire+attacking+nonDemon |",
    ),
    // D-1387. Declaring the attackers is the whole condition.
    field(
        "Goldbug, Scrappy Scout",
        0x890c_14bd_1588_ee26,
        0xdc43_c12d_b224_4b8f,
        1,
        "IsPresent$ Human.attacking+Other |",
        "IsPresent$ Human.attacking+Other | NoResolvingCheck$ True |",
    ),
    // D-1194. Include kindred noncreature permanents of the named type.
    field(
        "Moonmist",
        0xfde4_18c2_bb45_9d1d,
        0x57ae_8da8_a35b_7703,
        1,
        "Defined$ Valid Creature.Human | Mode$ Transform",
        "Defined$ Valid Permanent.Human | Mode$ Transform",
    ),
    // D-1653. Only an opponent can be chosen for the discard.
    field(
        "Temporal Intervention",
        0x0f24_f55b_b785_fa5f,
        0x508f_7ca2_bb2a_53bf,
        1,
        "ValidTgts$ Player",
        "ValidTgts$ Opponent",
    ),
    // D-1652. The copy is made automatically. Casting it is optional.
    field(
        "Surge to Victory",
        0xe10f_5455_6f89_78e5,
        0x9a36_7db2_ed4f_f250,
        1,
        "CopyCard$ True",
        "CopyCard$ True | Optional$ True",
    ),
    // D-1249. The first event is from your graveyard. Milling
    // two matching cards also qualifies on the reverse face.
    field(
        "Grist, Voracious Larva",
        0x6b36_9d18_1f32_29c3,
        0xfd0b_9342_1696_b2b7,
        1,
        "Card.Self,Creature.YouCtrl",
        "Card.Self+YouOwn,Creature.YouCtrl+YouOwn",
    ),
    field(
        "Grist, the Plague Swarm",
        0x6b36_9d18_1f32_29c3,
        0xfd0b_9342_1696_b2b7,
        1,
        "ConditionCompare$ EQ1",
        "ConditionCompare$ GE1",
    ),
    // D-1188. The alternate cost lacks its second black mana symbol.
    field(
        "Charred Graverobber",
        0x68a8_9947_b463_fa49,
        0x2318_da8f_bf9c_57b1,
        1,
        "K:Escape:3 B ExileFromGrave<4/Card.Other/other>",
        "K:Escape:3 B B ExileFromGrave<4/Card.Other/other>",
    ),
    // D-1366. Only the mill and the unqualified chapter return.
    saga_return("The Grand Evolution", 0x13f2_bab2_85a9_cb9b, 0x58c7_e8b9_bc5d_4bb4).with_link(
        "Origin$ Graveyard | Hidden$ True | Destination$ Battlefield | ChangeType$ Creature.IsRemembered",
        "Origin$ Graveyard,Exile | Hidden$ True | Destination$ Battlefield | ChangeType$ Creature.IsRemembered",
    ),
    saga_return("The True Scriptures", 0x57b0_9ed6_c0df_c615, 0xad2e_f8a9_d9bf_93d1),
    saga_return("The Great Work", 0xd800_67c6_3179_6e7e, 0xbc6c_086b_6662_9036),
    // D-1365 and D-1022. This self-copy trigger is untargeted.
    field(
        "Genesis Storm",
        0x22aa_3612_fbb0_5c2f,
        0x424b_92d6_d670_eb93,
        1,
        "Amount$ X | MayChooseTarget$ True",
        "Amount$ X",
    ),
    field(
        "Urza's Bauble",
        0x15d1_77c0_e1c5_8241,
        0xd0cf_1cd0_ba79_fe16,
        1,
        "AB$ Reveal | Cost$",
        "AB$ RevealHand | Look$ True | Cost$",
    ),
    // D-1291. Life loss precedes the activator's draw.
    field(
        "Xantcha, Sleeper Agent",
        0xfbc8_127c_5e52_70d7,
        0x80ec_27c2_b9bb_e17e,
        1,
        "AB$ Draw | Cost$ 3 | NumCards$ 1 | Activator$ Player | SubAbility$ DBLoseLife",
        "AB$ LoseLife | Cost$ 3 | LifeAmount$ 2 | Defined$ CardController | Activator$ Player | SubAbility$ DBDraw",
    ).with_link("SVar:DBLoseLife:DB$ LoseLife | LifeAmount$ 2 | Defined$ CardController",
        "SVar:DBDraw:DB$ Draw | NumCards$ 1 | Defined$ You"),
    // D-1273. Put the draw before the emblem at resolution.
    field(
        "Tamiyo, Field Researcher",
        0xa2f5_a346_10c0_d8b7,
        0x5f18_4c06_b319_4009,
        1,
        "AB$ Effect | Cost$ SubCounter<7/LOYALTY> | Planeswalker$ True | Ultimate$ True | Name$ Emblem — Tamiyo, Field Researcher | Image$ emblem_tamiyo_field_researcher | StaticAbilities$ Omniscience | Stackable$ False | Duration$ Permanent | AILogic$ Always | SubAbility$ DBDraw",
        "AB$ Draw | Cost$ SubCounter<7/LOYALTY> | Planeswalker$ True | Ultimate$ True | NumCards$ 3 | SubAbility$ GrantEmblem",
    ).with_link("SVar:DBDraw:DB$ Draw | NumCards$ 3",
        "SVar:GrantEmblem:DB$ Effect | Name$ Emblem | StaticAbilities$ Omniscience | Duration$ Permanent"),
    // D-1350. Chapter II refers to the entire nonland group.
    field(
        "Kiora Bests the Sea God",
        0x9fab_e8de_7ff8_951e,
        0xf37c_6a15_ee76_8060,
        1,
        "DB$ PumpAll | Defined$ Targeted | ValidCards$ Creature |",
        "DB$ PumpAll | Defined$ Targeted | ValidCards$ Permanent.nonLand |",
    ),
    // D-1235. A manifested nonpermanent card in exile can be chosen too.
    field(
        "Bronzebeak Foragers",
        0xa674_7f3f_ccf6_7229,
        0x7217_8806_8272_0629,
        1,
        "Permanent.ExiledWithSource+cmcEQX",
        "Card.ExiledWithSource+cmcEQX",
    ),
    // D-1216. Only the remainder goes on the bottom at random.
    field(
        "Vivien Reid",
        0x96ad_6b20_ca25_e5cd,
        0x67e6_e423_f484_f063,
        1,
        "DigNum$ 4 |",
        "DigNum$ 4 | RestRandomOrder$ True |",
    ),
    // D-1106. Two pending triggers need not resolve on the same host.
    field(
        "Maddening Hex",
        0x677d_e947_9856_6db9,
        0x85bd_51a1_b375_4497,
        1,
        "DB$ DealDamage | Defined$ Player.EnchantedBy |",
        "DB$ DealDamage | Defined$ TriggeredActivator |",
    ),
    // D-1022. The token has both creature types.
    field(
        "Jirina Kudro",
        0x268d_cab9_0610_7cce,
        0xb693_5344_7b7d_a4e3,
        1,
        "TokenScript$ w_1_1_human |",
        "TokenScript$ w_1_1_human_soldier |",
    ),
    // D-1022. Neither self-copy trigger offers new targets.
    field(
        "Empyrial Storm",
        0x0122_de86_3ac2_1183,
        0x32e5_ef1b_666d_2d10,
        1,
        "Amount$ X | MayChooseTarget$ True",
        "Amount$ X",
    ),
    field(
        "Hatut Zeraze Strike Force",
        0x615d_2736_acec_6e12,
        0x1c10_979b_2406_9aec,
        1,
        "Amount$ X | MayChooseTarget$ True",
        "Amount$ X",
    ),
    // D-631. The printed target restriction is missing from the ability.
    field(
        "Compleat Devotion",
        0xf663_ec9e_25a3_7f4a,
        0x1a82_135b_2db8_1577,
        1,
        "ValidTgts$ Creature |",
        "ValidTgts$ Creature.YouCtrl |",
    ),
    // D-632. Count each matching card once, including split cards.
    field(
        "Runechanter's Pike",
        0xde10_058b_c20d_41b2,
        0x2b2c_55a2_f7fb_065b,
        1,
        "Count$ValidGraveyard Instant.YouOwn/Plus.Y",
        "Count$ValidGraveyard Instant.YouOwn,Sorcery.YouOwn",
    ),
    // D-2637. Expire the delayed cast trigger at cleanup.
    field(
        "Narset Transcendent",
        0x72b3_ff1a_48bb_a68c,
        0xff56_2680_e894_407b,
        1,
        "Stackable$ False | Mode$ SpellCast",
        "Stackable$ False | Mode$ SpellCast | ThisTurn$ True",
    ),
    // D-2634. Only the full Ctrl suffix tests the controller.
    field(
        "Curse of Clinging Webs",
        0x315a_7567_6085_828b,
        0xb84d_daa4_ea07_3361,
        1,
        "Creature.EnchantedPlayerCtr+!token",
        "Creature.EnchantedPlayerCtrl+!token",
    ),
    // D-2824. The sacrificing creature cannot be its own target.
    field(
        "Torch Courier",
        0xe5ae_3dcd_938a_9fef,
        0xea11_50c9_96dd_451b,
        1,
        "ValidTgts$ Creature",
        "ValidTgts$ Creature.Other",
    ),
    // D-2633. The immediate return specifies the trigger controller.
    field(
        "Meneldor, Swift Savior",
        0x2b48_9c8f_bba5_7536,
        0x7256_94c2_c7d4_805d,
        1,
        "Origin$ All | Destination$ Battlefield",
        "Origin$ All | Destination$ Battlefield | GainControl$ True",
    ),
    // D-617. Public Oracle and a script's controller flag can differ
    // even where an ownership restriction normally hides the difference.
    field(
        "Felidar Guardian",
        0x3ea2_7640_dff6_bbd2,
        0xf5d8_2adc_bd0c_9ee8,
        1,
        " | GainControl$ True",
        "",
    ),
    field(
        "Charming Prince",
        0xf342_8929_b5ef_99c3,
        0xa241_2daf_8cea_a91f,
        1,
        "Defined$ DelayTriggerRememberedLKI",
        "Defined$ DelayTriggerRememberedLKI | GainControl$ True",
    ),
    field(
        "Phyrexian Delver",
        0xb98e_db38_31b9_9a7c,
        0x81f1_5170_1ce2_b779,
        1,
        " | GainControl$ True",
        "",
    ),
    field(
        "Terastodon",
        0x8e9d_fe18_f021_be5d,
        0x34be_65e1_a811_5912,
        1,
        "Execute$ TrigDestroy |",
        "Execute$ TrigDestroy | OptionalDecider$ You |",
    ),
    field(
        "Compound Fracture",
        0xd6ab_583f_3a52_0644,
        0xe5f2_79ee_5bb5_dfc3,
        1,
        "Count$ValidGraveyard Card.named",
        "Count$ValidGraveyard Card.YouOwn+named",
    ),
    field(
        "Growth Cycle",
        0xadab_9475_38f8_2f53,
        0x231d_9705_ea31_94f7,
        1,
        "Count$ValidGraveyard Card.named",
        "Count$ValidGraveyard Card.YouOwn+named",
    ),
    field(
        "Timberpack Wolf",
        0x960b_6a23_e887_147c,
        0x0738_7abb_ba2d_e4aa,
        1,
        "+YouCtrl/Minus.1",
        "+YouCtrl+Other",
    ),
    field(
        "Aggressive Sabotage",
        0x0605_0528_1618_8661,
        0x747a_8603_f10d_74d1,
        1,
        "ValidTgts$ Opponent",
        "ValidTgts$ Player",
    ),
    field(
        "Amoeboid Changeling",
        0x76dd_4a1e_4cbd_e959,
        0x4585_a6b4_8998_8728,
        1,
        "Types$ Creature | RemoveCreatureTypes$ True",
        "RemoveCreatureTypes$ True",
    ),
    field(
        "Battle Cry Goblin",
        0x52eb_5be4_5c7b_3aa6,
        0xf7f2_0612_252d_f103,
        1,
        "ValidCards$ Creature.Goblin+YouCtrl",
        "ValidCards$ Goblin.YouCtrl",
    ),
    field(
        "Black Sun's Twilight",
        0x54e1_47e8_9fdb_a24a,
        0x9fce_2de2_4e85_89ae,
        1,
        "Hidden$ True",
        "Hidden$ True | Mandatory$ True",
    ),
    // D-2115. A paid offer still permits declining the copy.
    field(
        "Chain Lightning",
        0xdda5_3292_9a57_e51c,
        0xd708_e37a_5ecd_3425,
        1,
        "Controller$ TargetedOrController | UnlessPayer$",
        "Controller$ TargetedOrController | Optional$ True | UnlessPayer$",
    ),
    field(
        "Chain of Plasma",
        0xcce1_59ac_b48f_33e0,
        0xdd6a_0780_ca20_8167,
        1,
        "Controller$ TargetedOrController | UnlessPayer$",
        "Controller$ TargetedOrController | Optional$ True | UnlessPayer$",
    ),
    field(
        "Chain of Vapor",
        0x6ede_b858_179b_1060,
        0x89c8_3000_8700_9cdd,
        1,
        "Controller$ TargetedController | UnlessPayer$",
        "Controller$ TargetedController | Optional$ True | UnlessPayer$",
    ),
    field(
        "Chain Stasis",
        0x5c36_8027_e00a_ac84,
        0x994e_83b6_6486_6a1c,
        1,
        "Controller$ TargetedController | UnlessPayer$",
        "Controller$ TargetedController | Optional$ True | UnlessPayer$",
    ),
    field(
        "String of Disappearances",
        0x5d48_73d9_59a8_6e6b,
        0xe397_f371_0f1e_9f48,
        1,
        "ConditionDefined$ Targeted | ConditionPresent$ Permanent | ConditionCompare$ GE1",
        "Optional$ True",
    ),
    field(
        "Clash of Realities",
        0xa446_2d11_cffd_de46,
        0x76f1_b4d5_8de4_5466,
        1,
        "Affected$ Creature.Spirit",
        "Affected$ Spirit",
    ),
    field(
        "Corpse Traders",
        0x676c_dfec_7fb0_e481,
        0xb47d_4e1e_14a8_7460,
        1,
        "ValidTgts$ Player",
        "ValidTgts$ Opponent",
    ),
    field(
        "Creepy Doll",
        0xbd48_f229_fad2_8d89,
        0x469c_24a0_e302_ced5,
        1,
        " | NoRegen$ False",
        "",
    ),
    field(
        "Death Baron",
        0x1624_162d_cf6c_497c,
        0xc786_6294_8c6e_3b34,
        1,
        "Affected$ Creature.Zombie+Other+YouCtrl,Creature.Skeleton+YouCtrl",
        "Affected$ Zombie.Other+YouCtrl,Skeleton.YouCtrl",
    ),
    field(
        "Dread Rider",
        0x7003_945d_7826_61a1,
        0xd3de_fec7_384f_ad88,
        1,
        "ValidTgts$ Player",
        "ValidTgts$ Opponent",
    ),
    field(
        "Earthquake Dragon",
        0x2701_4d4e_a046_f0f5,
        0xcf33_0ed7_1479_ac9a,
        1,
        "Count$Valid Creature.Dragon+YouCtrl$CardManaCost",
        "Count$Valid Dragon.YouCtrl$CardManaCost",
    ),
    field(
        "For the Ancestors",
        0x4236_8ab8_a113_597f,
        0xe9b9_5abe_31cd_9fdc,
        1,
        "ChangeValid$ Creature.ChosenType",
        "ChangeValid$ Card.ChosenType",
    ),
    field(
        "Gallifrey Stands",
        0x8920_6127_12f8_b4d5,
        0x4f91_db26_f69e_2689,
        1,
        "Origin$ Hand | Destination$ Battlefield | ChangeType$ Card.Doctor",
        "Origin$ Hand | Destination$ Battlefield | ChangeType$ Creature.Doctor",
    ),
    field(
        "Genji Glove",
        0x4186_b790_f392_e9a3,
        0xa481_753b_1ba7_11ac,
        1,
        "DB$ Untap | Defined$ Equipped",
        "DB$ Untap | Defined$ TriggeredAttacker",
    ),
    field(
        "Guardian Project",
        0x1651_0954_55a4_3839,
        0xfbd9_2b60_6b3f_7cbd,
        1,
        "+doesNotShareNameWith YourGraveyard+doesNotShareNameWith OtherYourBattlefield",
        " | CheckSVar$ X",
    ),
    field(
        "Kediss, Emberclaw Familiar",
        0x700e_450c_48f0_26f9,
        0x106e_490a_ea18_7e4a,
        1,
        "ValidTarget$ Player",
        "ValidTarget$ Opponent",
    ),
    field(
        "Rodolf Duskbringer",
        0xcf31_e7d3_c584_a39c,
        0xcf32_31d4_2047_0b7b,
        1,
        " | CheckSVar$ X",
        "",
    ),
    field(
        "Sorin, Imperious Bloodlord",
        0x7daa_42e5_dc92_8920,
        0x6999_b338_56e5_2efd,
        1,
        "ConditionDefined$ RememberedLKI | ConditionPresent$ Creature",
        "ConditionDefined$ RememberedLKI | ConditionPresent$ Card",
    ),
    field(
        "Kappa Cannoneer",
        0xf4b9_705a_4a11_c156,
        0x8180_6076_0142_c385,
        1,
        "ValidCard$ Artifact.YouCtrl",
        "ValidCard$ Card.Self,Artifact.Other+YouCtrl",
    ),
    field(
        "Kishla Skimmer",
        0x71cf_bc94_aa0e_5984,
        0x21b3_939d_475f_b101,
        1,
        "ValidCard$ Card | Execute$ TrigDraw",
        "ValidCard$ Card.YouOwn | Execute$ TrigDraw",
    ),
    field(
        "Knight of the Mists",
        0xf4dd_518b_c582_a0d2,
        0xc8d5_3818_bea3_f962,
        1,
        "ValidTgts$ Creature.Knight",
        "ValidTgts$ Knight",
    ),
    field(
        "Kumena's Speaker",
        0x3dd7_19a7_0156_0f46,
        0x79a5_07b6_4439_7b0e,
        1,
        "IsPresent$ Island.YouCtrl,Creature.Merfolk+Other+YouCtrl",
        "IsPresent$ Island.YouCtrl,Merfolk.Other+YouCtrl",
    ),
    field(
        "Lowland Oaf",
        0x2af1_78a4_1c0a_3613,
        0xada0_ec4f_1b3c_3358,
        1,
        "ValidTgts$ Goblin.YouCtrl",
        "ValidTgts$ Creature.Goblin+YouCtrl",
    ),
    field(
        "Mindwhip Sliver",
        0x058f_0321_5b26_bb94,
        0xb5ee_cece_dcfa_9602,
        1,
        "Mode$ Random",
        "Mode$ Random | SorcerySpeed$ True",
    ),
    field(
        "Mordant Dragon",
        0x23be_e243_e203_7962,
        0x0ba1_7b52_6c07_6ae3,
        1,
        "SVar:X:Count$CardPower",
        "SVar:X:TriggerCount$DamageAmount",
    ),
    field(
        "Nazgûl",
        0x2667_b97e_77de_9c6d,
        0x8e19_d711_c111_2d1a,
        1,
        "ValidCards$ Creature.Wraith+YouCtrl",
        "ValidCards$ Wraith.YouCtrl",
    ),
    field(
        "Norn's Choirmaster",
        0x97e2_9a7d_eb9e_762d,
        0x39f4_b59b_df68_fb21,
        2,
        "ValidCard$ Card.IsCommander+YouOwn",
        "ValidCard$ Card.IsCommander+YouCtrl",
    ),
    field(
        "Origin of the Avengers",
        0x97a2_7a6d_3135_acbf,
        0x14ec_1fc1_9648_d3de,
        1,
        "ChangeType$ Hero.cmcLE3",
        "ChangeType$ Creature.Hero+cmcLE3",
    ),
    field(
        "Pilfering Imp",
        0x74f4_adeb_e394_c9a7,
        0x3558_b1f8_afda_43f7,
        1,
        "ValidTgts$ Player",
        "ValidTgts$ Opponent",
    ),
    field(
        "Psychic Spear",
        0x7dce_6b78_ad3c_c74c,
        0x442b_058e_4063_ce46,
        1,
        "DiscardValid$ Creature.Spirit,Instant.Arcane,Sorcery.Arcane",
        "DiscardValid$ Card.Spirit,Instant.Arcane,Sorcery.Arcane",
    ),
    field(
        "Rescue Retriever",
        0xedba_56f0_a127_5a50,
        0x6a18_df3c_6079_7be3,
        1,
        " | IsCombat$ True",
        "",
    ),
    field(
        "Revelation of Power",
        0xcbd6_df44_22e0_b8f9,
        0x9acc_1ed3_8f83_ecde,
        1,
        "ConditionPresent$ Card.HasCounters",
        "ConditionDefined$ Targeted | ConditionPresent$ Card.HasCounters",
    ),
    field(
        "Rising Populace",
        0x7e15_26d8_e749_8b4b,
        0xbf4d_1944_4178_0f6b,
        1,
        "ValidCard$ Creature.Other+YouCtrl,Planeswalker.YouCtrl",
        "ValidCard$ Creature.Other+YouCtrl,Planeswalker.Other+YouCtrl",
    ),
    field(
        "Streambed Aquitects",
        0xc0ca_bf25_ff41_8afa,
        0xd498_7e7f_ba58_e5d5,
        1,
        "ValidTgts$ Merfolk",
        "ValidTgts$ Creature.Merfolk",
    ),
    field(
        "Swarmyard Massacre",
        0x37d0_d379_5ea4_2deb,
        0xb82f_bba5_9b81_1fc5,
        1,
        "Count$Valid Insect.YouCtrl,Rat.YouCtrl,Spider.YouCtrl,Squirrel.YouCtrl",
        "Count$Valid Creature.Insect+YouCtrl,Creature.Rat+YouCtrl,Creature.Spider+YouCtrl,Creature.Squirrel+YouCtrl",
    ),
    field(
        "Sword of the Paruns",
        0x5264_3dea_7e3d_f60f,
        0x8cb1_8a65_f283_71bf,
        1,
        "Defined$ Equipped | IsPresent$ Card.EquippedBy",
        "Defined$ Equipped",
    ),
    field(
        "Szarel, Genesis Shepherd",
        0x681e_9a4e_ed88_f69b,
        0x2dcf_0a05_1756_76be,
        1,
        "ValidTgts$ Creature.Other+YouCtrl",
        "ValidTgts$ Creature.Other",
    ),
    field(
        "The Torment of Gollum",
        0x87e2_48d5_a0b6_180c,
        0x5f2a_ae77_d5bf_f771,
        1,
        "ValidTgts$ Player",
        "ValidTgts$ Opponent",
    ),
    field(
        "The Weaver King",
        0x6e0e_2f36_2d4c_280e,
        0x06f3_1f2a_80d8_cc41,
        1,
        "Hidden$ True",
        "Hidden$ True | Mandatory$ True",
    ),
    field(
        "Timeless Witness",
        0x1337_0880_37a0_597f,
        0x64bb_a67b_ed7a_8425,
        1,
        " | OptionalDecider$ You",
        "",
    ),
    field(
        "Tomb Fortress",
        0xf99f_9ed5_4c4b_83ea,
        0x0112_dce6_00ad_8f6b,
        1,
        "Hidden$ True",
        "Hidden$ True | Mandatory$ True",
    ),
    field(
        "Tomb Tyrant",
        0x69c0_5dc9_fd9d_113b,
        0x90f9_7034_ddce_ddab,
        1,
        "ChangeType$ Zombie.YouOwn",
        "ChangeType$ Creature.Zombie+YouOwn",
    ),
    field(
        "Vivid Revival",
        0x95f1_d240_b69a_67b1,
        0x9c45_1038_e70f_f7b3,
        1,
        "ValidTgts$ Card.MultiColor",
        "ValidTgts$ Card.MultiColor+YouOwn",
    ),
    field(
        "Firion, Wild Rose Warrior",
        0xf709_7429_8c94_fa1e,
        0xa8a8_c8f2_9b16_7e53,
        1,
        "ValidCard$ Equipment.YouCtrl+!token+Other",
        "ValidCard$ Equipment.YouCtrl+!token",
    ),
    field(
        "Gisa and Geralf",
        0xe41f_e1a3_7b60_3a9b,
        0xa009_9a12_7248_be5b,
        1,
        "Affected$ Zombie.YouCtrl",
        "Affected$ Creature.Zombie+YouOwn",
    ),
    field(
        "Windbrisk Heights",
        0x00f0_42b8_f294_6bae,
        0xfcb9_81d9_6cc3_a3ea,
        1,
        " | PlayerTurn$ True",
        "",
    ),
    field(
        "Éowyn, Shieldmaiden",
        0x4be4_b816_9924_2886,
        0x7fd4_f3e2_03ff_8f75,
        1,
        "Count$ThisTurnEntered_Battlefield_Creature.Human+StrictlyOther+YouCtrl",
        "Count$ThisTurnEntered_Battlefield_Human.StrictlyOther+YouCtrl",
    ),
];

#[cfg(test)]
mod tests {
    use super::*;
    use crate::forge::{self, Known, Library, compile, parse};

    #[test]
    fn every_reviewed_name_remains_blocked_without_the_two_pinned_inputs() {
        let mut names = std::collections::BTreeSet::new();
        for fix in CORRECTIONS {
            let name = fix.name;
            assert!(names.insert(name), "duplicate correction for {name}");
            assert!(!fix.before.is_empty() && fix.count > 0 && fix.before != fix.after);
            let text = format!("Name:{name}\nManaCost:0\nTypes:Artifact");
            let raw = parse(&text).unwrap();
            let errs = compile(&raw, &Known::default()).unwrap_err();
            assert!(
                errs.contains("script:differs from the card"),
                "{name}: {errs:?}"
            );
            assert!(fix.apply(&text, "").is_none());
        }
    }

    #[test]
    #[ignore = "requires pinned Forge scripts and a local Scryfall bulk cache"]
    fn reviewed_local_imports() {
        let cards = forge::read_scripts(&forge::cards_dir()).unwrap();
        let tokens = forge::read_scripts(&forge::tokens_dir()).unwrap();
        let oracle = crate::scryfall::load_bulk().unwrap();
        let lib = Library::build(&cards, &tokens, Some(&oracle));
        let sources: std::collections::BTreeMap<_, _> = cards
            .iter()
            .map(|(_, text)| (fingerprint(text), text.as_str()))
            .collect();
        for fix in CORRECTIONS {
            let name = fix.name;
            let text = *sources
                .get(&fix.source)
                .unwrap_or_else(|| panic!("changed Forge source for {name}"));
            let script = parse(text).unwrap();
            let key = &script.faces[0].name;
            let pair = wording(oracle.get(key).unwrap()).unwrap();
            let words = pair.as_ref();
            assert!(
                fix.apply(text, words).is_some(),
                "changed wording or field for {name}"
            );
            let changed = format!("{text}\n");
            for (source, oracle) in [(changed.as_str(), words), (text, "")] {
                let raw = parse(source).unwrap();
                let errs =
                    forge::translate::compile_import(&raw, &lib.known, Some((source, oracle)))
                        .unwrap_err();
                assert!(
                    errs.contains("script:differs from the card"),
                    "{name}: {errs:?}"
                );
            }
            assert!(
                lib.cards.contains_key(key),
                "{name}: {:?}",
                lib.blocked.get(key)
            );
        }
    }

    #[test]
    fn restricting_a_search_requires_both_reviewed_inputs() {
        let text = "Name:Test Quiet Echostone\nTypes:Artifact\nA:AB$ ChangeZone | Origin$ Library | ChangeType$ Bird | Destination$ Graveyard";
        let words = "Search your library for a Bird permanent card and put it into your graveyard.";
        let fix = field(
            "Test Quiet Echostone",
            fingerprint(text),
            fingerprint(words),
            1,
            "ChangeType$ Bird |",
            "ChangeType$ Permanent.Bird |",
        );
        let face = fix.apply(text, words).unwrap();
        assert_eq!(face.abilities[0].get("ChangeType"), Some("Permanent.Bird"));
        assert_eq!(face.abilities[0].get("Destination"), Some("Graveyard"));
        assert!(
            fix.apply(
                &text.replace("Destination$ Graveyard", "Destination$ Hand"),
                words
            )
            .is_none()
        );
        assert!(fix.apply(text, &words.replace("permanent ", "")).is_none());
    }

    #[test]
    fn removing_a_controller_override_requires_both_reviewed_inputs() {
        let text = "Name:Test Cloud Nest\nTypes:Enchantment Aura\nT:Mode$ ChangesZone | TriggerController$ TriggeredCardController | Execute$ Raise\nSVar:Raise:DB$ ChangeZone | Destination$ Battlefield";
        let words =
            "When enchanted creature dies, return it to the battlefield under its owner's control.";
        let fix = field(
            "Test Cloud Nest",
            fingerprint(text),
            fingerprint(words),
            1,
            " | TriggerController$ TriggeredCardController",
            "",
        );
        let face = fix.apply(text, words).unwrap();
        assert_eq!(face.triggers[0].get("TriggerController"), None);
        assert_eq!(face.triggers[0].get("Execute"), Some("Raise"));
        assert!(
            fix.apply(
                &text.replace("Destination$ Battlefield", "Destination$ Hand"),
                words
            )
            .is_none()
        );
        assert!(
            fix.apply(text, &words.replace("its owner's", "your"))
                .is_none()
        );
    }

    #[test]
    fn token_field_requires_a_matching_script_and_wording_even_when_the_field_is_unchanged() {
        let text = "Name:Test Patrol\nManaCost:1\nTypes:Sorcery\nA:SP$ Token | TokenScript$ test_band | TokenOwner$ You";
        let words = "Create a Human Soldier creature token.";
        let fix = field(
            "Test Patrol",
            fingerprint(text),
            fingerprint(words),
            1,
            "TokenScript$ test_band |",
            "TokenScript$ test_band_soldier |",
        );
        let face = fix.apply(text, words).unwrap();
        assert_eq!(
            face.abilities[0].get("TokenScript"),
            Some("test_band_soldier")
        );
        assert!(
            fix.apply(&text.replace("ManaCost:1", "ManaCost:2"), words)
                .is_none()
        );
        assert!(
            fix.apply(text, &words.replace("Soldier", "Scout"))
                .is_none()
        );
    }

    #[test]
    fn all_front_chapter_changes_require_a_matching_pair_of_faces() {
        let text = "Name:Test Cloud\nTypes:Enchantment Saga\nAlternateMode:DoubleFaced\nSVar:Bind:DB$ Animate | Types$ Creature,Artifact,Wall\nSVar:Gift:DB$ Token | TokenScript$ test_bird | PumpKeywords$ Haste\nSVar:Break:DB$ DestroyAll | ValidCards$ Creature.Wall\nSVar:Return:DB$ ChangeZone | Defined$ Remembered | Origin$ Exile | Destination$ Battlefield | Transformed$ True | SubAbility$ DBCleanup\nALTERNATE\nName:Test Rain\nTypes:Land";
        let pair = "Destroy all Walls. Return this card under your control.\0Add one mana.";
        let fix = transformed_chapter("Test Cloud", fingerprint(text), fingerprint(pair));
        let front = fix.apply(text, pair).unwrap();
        assert!(front.svars["Bind"].contains("RemoveCreatureTypes$ True"));
        assert!(front.svars["Gift"].contains("PumpDuration$ EOT"));
        assert!(front.svars["Break"].contains("ValidCards$ Wall"));
        assert!(front.svars["Return"].contains("GainControl$ True"));
        assert!(fix.apply(&text.replace("Wall", "Bird"), pair).is_none());
        assert!(fix.apply(&text.replace("Rain", "Snow"), pair).is_none());
        assert!(
            fix.apply(text, &pair.replace("your", "its owner's"))
                .is_none()
        );
        assert!(fix.apply(text, &pair.replace("one", "two")).is_none());
    }

    #[test]
    fn reviewed_back_face_requires_unchanged_front_and_both_wordings() {
        let source = "Name:Test Morning\nTypes:Creature Bird\nAlternateMode:DoubleFaced\nALTERNATE\nName:Test Night\nTypes:Enchantment Saga\nSVar:Find:DB$ ChangeZone | Defined$ Remembered | Origin$ Exile | Destination$ Battlefield | SubAbility$ DBCleanup";
        let pair = "Flying\0Exile this Saga, then return it to the battlefield.";
        let fix = saga_return("Test Night", fingerprint(source), fingerprint(pair));
        let face = fix.apply(source, pair).unwrap();
        assert_eq!(
            face.oracle.as_deref(),
            pair.split_once('\0').map(|(_, s)| s)
        );
        assert!(face.svars["Find"].contains("GainControl$ True"));
        assert!(
            fix.apply(source, &pair.replace("Flying", "Reach"))
                .is_none()
        );
        assert!(
            fix.apply(source, &pair.replace("Saga", "permanent"))
                .is_none()
        );
        assert!(
            fix.apply(&source.replace("Morning", "Noon"), pair)
                .is_none()
        );
        let bad = field(
            "Test Night",
            fingerprint(source),
            fingerprint(pair),
            1,
            "Bird",
            "Fox",
        );
        assert!(bad.apply(source, pair).is_none());
        let morning = field(
            "Test Morning",
            fingerprint(source),
            fingerprint(pair),
            1,
            "Bird",
            "Fox",
        );
        let front = morning.apply(source, pair).unwrap();
        assert_eq!(front.oracle.as_deref(), Some("Flying"));
        assert_eq!(front.types, ["Creature", "Fox"]);
        assert!(
            morning
                .apply(source, &pair.replace("Saga", "permanent"))
                .is_none()
        );
        assert!(
            morning
                .with_link("Saga", "Aura")
                .apply(source, pair)
                .is_none()
        );
    }

    #[test]
    fn reviewed_inputs_must_still_match_in_full() {
        let text = "Name:Invented Twist\nTypes:Sorcery\nManaCost:B\nA:SP$ LoseLife | ValidTgts$ Player | LifeAmount$ 2";
        let oracle = "Target opponent loses 2 life.";
        let mut fix = Correction {
            name: "Invented Twist",
            source: fingerprint(text),
            wording: fingerprint(oracle),
            count: 1,
            before: "ValidTgts$ Player",
            after: "ValidTgts$ Opponent",
            linked: [None; 3],
        };
        let face = fix.apply(text, oracle).unwrap();
        assert_eq!(face.abilities[0].get("ValidTgts"), Some("Opponent"));
        assert_eq!(face.oracle.as_deref(), Some(oracle));
        assert!(
            fix.apply(&text.replace("Amount$ 2", "Amount$ 3"), oracle)
                .is_none()
        );
        assert!(fix.apply(text, "Target player loses 2 life.").is_none());
        fix.name = "Unknown Twist";
        assert!(fix.apply(text, oracle).is_none());
        fix.name = "Invented Twist";
        fix.count = 2;
        assert!(fix.apply(text, oracle).is_none());
    }
}
