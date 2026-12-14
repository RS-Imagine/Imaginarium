//! Operator-managed connection for the dedicated read-only preview. Reading
//! this record grants neither native Studio access nor formal-domain routing.
use serde::Deserialize;
use worker::{Bucket, Env, Url};

use super::{
    cloudink_attested::{self, REPORT_BINDING, VerifiedEvidence, digest_shape},
    cloudink_source::{CapturedIdentity, Failure, ReadResult, Source, capture_identity},
    site_origin,
};
use crate::cloudink_media::valid_origin;

const KEY: &str = "studio/v1/cloudink-attested/preview.json";
const MAX_RECORD: u64 = 2_048;
const LABEL: &str = "imaginarium-cloudink-preview";

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Record {
    schema: u16,
    reader_origin: String,
    source_origin: String,
    report_sha256: String,
}

pub(super) struct ManagedPreview {
    bucket: Bucket,
    identity: CapturedIdentity,
    record: Record,
    source: Source,
}

impl ManagedPreview {
    /// `None` is not applicable. A record that exists but cannot be
    /// validated never downgrades to a legacy flag or text-only reader.
    pub(super) async fn read(env: &Env, url: &Url) -> ReadResult<Option<Self>> {
        if !eligible_url(url) {
            return Ok(None);
        }
        let Ok(bucket) = env.bucket(REPORT_BINDING) else {
            return Ok(None);
        };
        let Some(object) = bucket.get(KEY).execute().await? else {
            return Ok(None);
        };
        let identity = capture_identity(&object, KEY, MAX_RECORD)?;
        let bytes = object.body().ok_or(Failure::Incomplete)?.bytes().await?;
        if bytes.len() as u64 != identity.length {
            return Err(Failure::Incomplete);
        }
        let record: Record = serde_json::from_slice(&bytes).map_err(|_| Failure::Format)?;
        if record.schema != 1
            || record.reader_origin != url.origin().ascii_serialization()
            || record.source_origin == record.reader_origin
            || !valid_origin(&record.source_origin)
            || !Url::parse(&record.source_origin).is_ok_and(|old| site_origin(&old))
            || !digest_shape(&record.report_sha256)
        {
            return Err(Failure::Format);
        }
        let source = Source::at_origin(env, &record.source_origin).ok_or(Failure::Uninitialized)?;
        Ok(Some(Self {
            bucket,
            identity,
            record,
            source,
        }))
    }

    pub(super) fn source(&self) -> &Source {
        &self.source
    }

    pub(super) fn source_origin(&self) -> &str {
        &self.record.source_origin
    }

    pub(super) async fn evidence(&self) -> ReadResult<VerifiedEvidence<'_>> {
        let proof =
            cloudink_attested::load_digest(&self.bucket, &self.source, &self.record.report_sha256)
                .await?;
        self.finish(&proof).await?;
        Ok(proof)
    }

    /// Call after preparing HTML or an unconsumed media Response, before
    /// handing it to the runtime. A same-ETag rewrite changes R2 version.
    pub(super) async fn finish(&self, proof: &VerifiedEvidence<'_>) -> ReadResult<()> {
        proof.confirm_current(&self.source).await?;
        if !self.bucket.head(KEY).await?.is_some_and(|object| {
            capture_identity(&object, KEY, MAX_RECORD)
                .is_ok_and(|identity| identity == self.identity)
        }) {
            return Err(Failure::Changed);
        }
        Ok(())
    }
}

fn eligible_url(url: &Url) -> bool {
    // The platform-routed URL is authoritative. A dedicated Worker is
    // <service>.<tenant>.workers.dev, not an application-wide preview URL,
    // version alias, arbitrary host or custom/production domain.
    let Some(tenant) = url
        .domain()
        .and_then(|host| host.strip_suffix(".workers.dev"))
        .and_then(|service| service.strip_prefix(LABEL))
        .and_then(|rest| rest.strip_prefix('.'))
    else {
        return false;
    };
    !tenant.is_empty()
        && !tenant.contains('.')
        && url.username().is_empty()
        && url.password().is_none()
        && site_origin(url)
}
