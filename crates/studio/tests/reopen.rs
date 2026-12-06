//! Seam 1: reopening a finished Production (US 94, 95) and the retention of
//! its Working Files (US 96, 97). A reopen lists the changes the Operator
//! can make with what each costs and how many Working Files are reused,
//! then re-assembles making and charging only what changed. Working Files
//! are deleted once the retention passes; the Final Video and Publish Kit
//! stay, and reopening is refused from then on.

mod common;

use std::path::{Path, PathBuf};
use std::sync::Arc;

use common::{short_niche, studio, studio_with};
use providers::stand_in::{
    StandInImages, StandInMusic, StandInQuality, StandInSoundEffects, StandInSpeech, StandInVideo,
    StandInWriter,
};
use providers::{Capability, Cost, Providers};
use studio::{
    CaptionStyle, Clock, LineChange, NarratorVoice, ProductionId, ProductionStatus, ReopenChanges,
    ReopenError, SceneChange, StartProduction, Studio, generated_music_cost,
};

const IDEA: &str = "Penunggu Jembatan Ancol: sopir ojol yang selalu dapat order jam 9 malam.";

fn manual(niche: studio::NicheId, dry_run: bool) -> StartProduction {
    StartProduction {
        niche,
        idea: IDEA.into(),
        format: None,
        video_budget: None,
        dry_run,
        narrator_voice: None,
    }
}

/// Real providers (scripted stand-ins) that each report a price per call.
struct Priced {
    writer: StandInWriter,
    speech: StandInSpeech,
    images: StandInImages,
    video: StandInVideo,
    quality: StandInQuality,
    music: StandInMusic,
    sound_effects: StandInSoundEffects,
}

impl Priced {
    fn new() -> Self {
        let priced = Self {
            writer: StandInWriter::new(),
            speech: StandInSpeech::new(),
            images: StandInImages::new(),
            video: StandInVideo::new(),
            quality: StandInQuality::new(),
            music: StandInMusic::new(),
            sound_effects: StandInSoundEffects::new(),
        };
        priced.writer.script().charge(Cost::from_cents(2));
        priced.speech.script().charge(Cost::from_cents(1));
        priced.images.script().charge(Cost::from_cents(3));
        priced.video.script().charge(Cost::from_cents(7));
        priced.quality.script().charge(Cost::from_cents(1));
        priced.music.script().charge(Cost::from_cents(5));
        priced.sound_effects.script().charge(Cost::from_cents(1));
        priced
    }

    fn providers(&self) -> Providers {
        Providers {
            writer: Arc::new(self.writer.clone()),
            speech: Arc::new(self.speech.clone()),
            azure_speech: Arc::new(providers::stand_in::StandInSpeech::azure()),
            images: Arc::new(self.images.clone()),
            video: Arc::new(self.video.clone()),
            quality: Arc::new(self.quality.clone()),
            music: Arc::new(self.music.clone()),
            sound_effects: Arc::new(self.sound_effects.clone()),
            aligner: Arc::new(providers::stand_in::StandInAligner::new()),
            trends: Vec::new(),
        }
    }

    /// How often each provider was called so far.
    fn calls(&self) -> [u32; 6] {
        [
            self.writer.script().calls(),
            self.speech.script().calls(),
            self.images.script().calls(),
            self.video.script().calls(),
            self.music.script().calls(),
            self.sound_effects.script().calls(),
        ]
    }
}

/// Every file of the Production `id` on disk, as asset keys.
fn files_on_disk(assets: &Path, id: ProductionId) -> Vec<String> {
    fn walk(dir: &Path, root: &Path, found: &mut Vec<String>) {
        let Ok(entries) = std::fs::read_dir(dir) else {
            return;
        };
        for entry in entries.flatten() {
            let path: PathBuf = entry.path();
            if path.is_dir() {
                walk(&path, root, found);
            } else {
                let key = path.strip_prefix(root).unwrap().to_string_lossy();
                found.push(key.replace('\\', "/"));
            }
        }
    }
    let root = assets.join("productions").join(id.get().to_string());
    let mut found = Vec::new();
    walk(&root, &root, &mut found);
    found.sort();
    found
}

async fn finished(studio: &Studio, dry_run: bool) -> ProductionId {
    let niche = short_niche(studio).await;
    finished_in(studio, niche, dry_run).await
}

async fn finished_in(studio: &Studio, niche: studio::NicheId, dry_run: bool) -> ProductionId {
    let id = studio
        .start_production(manual(niche, dry_run))
        .await
        .unwrap();
    common::work_through_gates(studio, id).await;
    let production = studio.production(id).await.unwrap().unwrap();
    assert_eq!(production.status, ProductionStatus::Done);
    id
}

#[tokio::test]
async fn working_files_are_deleted_after_the_retention_keeping_the_final_video_and_publish_kit() {
    let harness = studio().await;
    let studio = harness
        .studio
        .clone()
        .with_working_files_retention(time::Duration::days(3));
    let id = finished(&studio, true).await;
    let delivered = studio.final_video(id).await.unwrap().expect("delivered");
    assert_eq!(
        delivered.working_files_until,
        delivered.made_at + time::Duration::days(3)
    );
    assert!(delivered.reopenable);
    let before = files_on_disk(harness.assets.path(), id);
    assert!(before.iter().any(|key| key.starts_with("line-")));

    harness.clock.advance(time::Duration::days(2));
    assert!(
        studio
            .delete_expired_working_files()
            .await
            .unwrap()
            .is_empty()
    );
    assert_eq!(files_on_disk(harness.assets.path(), id), before);
    let options = studio.reopen_options(id).await.unwrap().expect("done");
    assert!(!options.expired);

    // Past the retention, reopening is refused even before the clean-up.
    harness.clock.advance(time::Duration::days(1));
    let options = studio.reopen_options(id).await.unwrap().expect("done");
    assert!(options.expired);
    let changes = ReopenChanges {
        caption_style: Some(CaptionStyle::Karaoke),
        ..ReopenChanges::default()
    };
    assert!(matches!(
        studio.reopen_production(id, changes.clone()).await,
        Err(ReopenError::Expired)
    ));

    assert_eq!(
        studio.delete_expired_working_files().await.unwrap(),
        vec![id]
    );
    assert!(
        studio
            .delete_expired_working_files()
            .await
            .unwrap()
            .is_empty()
    );

    let kept = files_on_disk(harness.assets.path(), id);
    let mut expected = vec!["final.mp4".to_owned(), "publish-kit.txt".to_owned()];
    expected.extend(
        delivered
            .publish_kit
            .thumbnails
            .iter()
            .map(|option| option.file.key.clone()),
    );
    expected.sort();
    assert_eq!(kept, expected, "only the Final Video and Publish Kit stay");
    let voice = before.iter().find(|key| key.starts_with("line-")).unwrap();
    assert!(studio.production_asset(id, voice).await.unwrap().is_none());

    let delivered = studio
        .final_video(id)
        .await
        .unwrap()
        .expect("still delivered");
    assert!(!delivered.reopenable);
    assert_eq!(
        delivered.working_files_deleted_at,
        Some(studio_now(&harness))
    );
    assert!(matches!(
        studio.reopen_production(id, changes).await,
        Err(ReopenError::Expired)
    ));
    let activity = studio.production_activity(id).await.unwrap();
    assert!(
        activity
            .iter()
            .any(|entry| entry.message.contains("Working Files dihapus"))
    );
}

fn studio_now(harness: &common::Harness) -> time::OffsetDateTime {
    harness.clock.now()
}

#[tokio::test]
async fn only_a_finished_production_can_be_reopened() {
    let harness = studio().await;
    let studio = &harness.studio;
    let niche = short_niche(studio).await;
    let id = studio.start_production(manual(niche, true)).await.unwrap();
    common::work_to_storyboard_gate(studio, id).await;

    assert!(studio.reopen_options(id).await.unwrap().is_none());
    let changes = ReopenChanges {
        caption_style: Some(CaptionStyle::Minimal),
        ..ReopenChanges::default()
    };
    assert!(matches!(
        studio.reopen_production(id, changes.clone()).await,
        Err(ReopenError::NotDone)
    ));
    assert!(matches!(
        studio
            .reopen_production(ProductionId::from(999_999), changes)
            .await,
        Err(ReopenError::ProductionNotFound)
    ));
}

#[tokio::test]
async fn editing_a_line_voices_only_that_line_and_re_assembles() {
    let priced = Priced::new();
    let harness = studio_with(priced.providers()).await;
    let studio = &harness.studio;
    let id = finished(studio, false).await;
    let made_at = studio.final_video(id).await.unwrap().unwrap().made_at;
    let options = studio
        .reopen_options(id)
        .await
        .unwrap()
        .expect("reopenable");
    assert!(!options.expired);
    assert_eq!(options.captions, Some(CaptionStyle::BoldPop));
    let line = options.lines[1].clone();
    let other = options.lines[0].clone();
    assert_eq!(
        line.voice_price_per_1000_characters,
        providers::speech::ElevenLabsSpeech::PRICE_PER_1000_CHARACTERS,
        "the Narrator's default voice is ElevenLabs"
    );

    // Captions are free and reuse every Working File.
    let free = studio
        .estimate_reopen(
            id,
            &ReopenChanges {
                caption_style: Some(CaptionStyle::Karaoke),
                ..ReopenChanges::default()
            },
        )
        .await
        .unwrap();
    assert_eq!(free.cost, Cost::ZERO);
    assert_eq!(free.reused, options.working_files);
    assert!(matches!(
        studio.estimate_reopen(id, &ReopenChanges::default()).await,
        Err(ReopenError::NothingChanged)
    ));

    // A much longer Line: the voiced total leaves the ±10% tolerance, but
    // the Operator's words are kept rather than fitted again.
    let text = "Sejak tahun sembilan belas sembilan puluh delapan tidak ada seorang pun yang \
                tinggal di rumah tua itu, tetapi setiap malam lampu kamar atas selalu menyala \
                terang sampai pagi.";
    let changes = ReopenChanges {
        lines: vec![LineChange {
            line: line.id,
            text: text.into(),
        }],
        caption_style: Some(CaptionStyle::Karaoke),
        ..ReopenChanges::default()
    };
    let estimate = studio.estimate_reopen(id, &changes).await.unwrap();
    assert!(
        estimate.cost > Cost::ZERO,
        "voicing the Line costs something"
    );
    assert!(estimate.reused < options.working_files);
    let spent = studio.production_spending(id).await.unwrap().len();
    let calls = priced.calls();

    studio.reopen_production(id, changes).await.unwrap();
    let production = studio.production(id).await.unwrap().unwrap();
    assert_ne!(production.status, ProductionStatus::Done);
    assert!(studio.final_video(id).await.unwrap().is_none());
    assert!(matches!(
        studio
            .reopen_production(
                id,
                ReopenChanges {
                    music: true,
                    ..ReopenChanges::default()
                }
            )
            .await,
        Err(ReopenError::NotDone)
    ));

    harness.clock.advance(time::Duration::minutes(5));
    // The Storyboard Gate is Manual, yet a reopen does not wait at it.
    studio.work_until_idle().await.unwrap();
    let production = studio.production(id).await.unwrap().unwrap();
    assert_eq!(production.status, ProductionStatus::Done);

    let [writer, speech, images, video, music, sfx] = priced.calls();
    assert_eq!(speech, calls[1] + 1, "only the edited Line is voiced");
    assert_eq!(priced.speech.spoken().last().unwrap().text, text);
    assert_eq!(
        [writer, images, video, music, sfx],
        [calls[0], calls[2], calls[3], calls[4], calls[5]],
        "nothing else is made again"
    );
    let entries = studio.production_spending(id).await.unwrap();
    let new: Vec<_> = entries.iter().skip(spent).collect();
    assert_eq!(new.len(), 1, "{new:?}");
    assert_eq!(new[0].charge.capability, Capability::Speech);

    let delivered = studio
        .final_video(id)
        .await
        .unwrap()
        .expect("delivered again");
    assert!(
        delivered.made_at > made_at,
        "the Final Video is re-assembled"
    );
    let options = studio.reopen_options(id).await.unwrap().unwrap();
    assert_eq!(options.captions, Some(CaptionStyle::Karaoke));
    let edited = options.lines.iter().find(|l| l.id == line.id).unwrap();
    assert_eq!(edited.text, text);
    let kept = options.lines.iter().find(|l| l.id == other.id).unwrap();
    assert_eq!(kept.text, other.text);
}

#[tokio::test]
async fn regenerating_a_scene_and_changing_the_music_pays_only_for_those() {
    let priced = Priced::new();
    let harness = studio_with(priced.providers()).await;
    let studio = &harness.studio;
    let id = finished(studio, false).await;
    let options = studio
        .reopen_options(id)
        .await
        .unwrap()
        .expect("reopenable");
    let format = studio.production(id).await.unwrap().unwrap().format;
    assert_eq!(options.music.cost, generated_music_cost(format));
    let scene = options.scenes[1].clone();
    assert_eq!(scene.number, 2);
    assert!(scene.cost >= Cost::from_cents(3), "at least the still");
    assert!(options.scenes.len() >= 2);

    let feedback = "Jendela atas lebih terang, siluet perempuan samar di balik tirai.";
    let changes = ReopenChanges {
        music: true,
        scenes: vec![SceneChange {
            scene: scene.id,
            feedback: feedback.into(),
        }],
        ..ReopenChanges::default()
    };
    let estimate = studio.estimate_reopen(id, &changes).await.unwrap();
    assert_eq!(estimate.cost, scene.cost + options.music.cost);
    let replaced = 1 + scene.clips + 1; // still, its clips, the music
    assert_eq!(estimate.reused, options.working_files - replaced);
    assert_eq!(estimate.working_files, options.working_files);

    let spent = studio.production_spending(id).await.unwrap().len();
    let calls = priced.calls();
    studio.reopen_production(id, changes).await.unwrap();
    harness.clock.advance(time::Duration::minutes(5));
    studio.work_until_idle().await.unwrap();
    assert_eq!(
        studio.production(id).await.unwrap().unwrap().status,
        ProductionStatus::Done
    );

    let [writer, speech, images, video, music, sfx] = priced.calls();
    assert_eq!(images, calls[2] + 1, "one still");
    assert!(
        priced
            .images
            .requests()
            .last()
            .unwrap()
            .prompt
            .contains(feedback)
    );
    assert_eq!(video, calls[3] + scene.clips, "only that Scene's clips");
    assert_eq!(music, calls[4] + 1);
    assert_eq!(
        [writer, speech, sfx],
        [calls[0], calls[1], calls[5]],
        "nothing else"
    );
    let new: Vec<Capability> = studio
        .production_spending(id)
        .await
        .unwrap()
        .iter()
        .skip(spent)
        .map(|entry| entry.charge.capability)
        .collect();
    assert_eq!(new.iter().filter(|c| **c == Capability::Image).count(), 1);
    assert_eq!(new.iter().filter(|c| **c == Capability::Music).count(), 1);
    // The Niche's Quality Check judges the remade Scene again, and only it.
    assert_eq!(new.iter().filter(|c| **c == Capability::Quality).count(), 1);
    assert_eq!(new.len(), 3 + scene.clips as usize);

    let after = studio.reopen_options(id).await.unwrap().unwrap();
    for (old, new) in options.scenes.iter().zip(&after.scenes) {
        if old.id == scene.id {
            assert_ne!(new.still, old.still, "Scene 2 has a new still");
        } else {
            assert_eq!(new.still, old.still, "other stills are reused");
        }
    }
}

#[tokio::test]
async fn editing_a_line_spoken_by_an_azure_voice_is_estimated_free() {
    let priced = Priced::new();
    let harness = studio_with(priced.providers()).await;
    let studio = &harness.studio;
    let niche = short_niche(studio).await;
    let mut style = studio.niche(niche).await.unwrap().unwrap().style;
    style.narrator_voice = Some(NarratorVoice {
        id: "azure:id-ID-GadisNeural".into(),
        name: "Gadis".into(),
    });
    studio.edit_niche_style(niche, style).await.unwrap();
    let id = finished_in(studio, niche, false).await;

    let options = studio.reopen_options(id).await.unwrap().unwrap();
    let line = options.lines[0].clone();
    assert_eq!(line.voice_price_per_1000_characters, Cost::ZERO);
    let estimate = studio
        .estimate_reopen(
            id,
            &ReopenChanges {
                lines: vec![LineChange {
                    line: line.id,
                    text: "Malam itu, jembatan Ancol sepi sekali.".into(),
                }],
                ..ReopenChanges::default()
            },
        )
        .await
        .unwrap();
    assert_eq!(estimate.cost, Cost::ZERO, "Azure voices cost nothing");
}
