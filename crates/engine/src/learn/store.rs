//! Kho mạng trên đĩa: thay bản đang dùng một cách nguyên vẹn, giữ bản trước, quay về được.

use std::{
    fs::{self, File},
    io::{self, Write},
    path::{Path, PathBuf},
    sync::Arc,
};

use serde::{Deserialize, Serialize};

use super::{Recipe, Verdict};
use crate::{EVAL_VERSION, Net, service::Model};

const SCHEMA: u32 = 1;

/// Lý lịch của một mạng: học từ đâu, hơn bản nào, hơn bao nhiêu.
#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct Manifest {
    pub id: String,
    /// Bản đánh giá viết tay mà mạng này chỉnh thêm vào.
    pub eval_version: u32,
    pub engine_version: String,
    pub ruleset: String,
    /// Bản mà nó đã thắng.
    pub parent: String,
    pub samples: usize,
    pub recipe: Recipe,
    pub gate_nodes: u64,
    pub verdict: Verdict,
}

#[derive(Default, Serialize, Deserialize)]
struct Pointer {
    schema: u32,
    /// Không có là bản kèm ứng dụng.
    current: Option<String>,
    previous: Option<String>,
    /// Bản kèm ứng dụng lúc ghi. Ứng dụng kèm bản khác thì các bản tự học trước đó thôi được dùng,
    /// vì chúng chỉ hơn bản kèm cũ.
    #[serde(default)]
    bundled: String,
}

/// Thư mục chứa các mạng đã qua kiểm định. Chỉ một tiến trình ghi một lúc.
pub struct ModelStore {
    dir: PathBuf,
}

impl ModelStore {
    pub fn open(dir: impl Into<PathBuf>) -> io::Result<Self> {
        let dir = dir.into();
        fs::create_dir_all(&dir)?;
        Ok(Self { dir })
    }

    /// Bản nên dùng. Bản hiện tại hỏng thì lấy bản trước, vẫn hỏng thì lấy bản kèm ứng dụng,
    /// nên không bao giờ lỗi.
    pub fn load(&self) -> Model {
        let pointer = self.pointer();
        [pointer.current, pointer.previous]
            .into_iter()
            .map_while(|id| id)
            .find_map(|id| self.read(&id))
            .unwrap_or_else(Model::bundled)
    }

    /// Dùng `net` từ nay. Mất điện giữa chừng thì bản cũ vẫn còn nguyên.
    pub fn promote(&self, net: &Arc<Net>, manifest: &Manifest) -> io::Result<Model> {
        let model = Model::new(net.clone());
        let old = self.load();
        if manifest.id != model.id() || !manifest.verdict.better() {
            return Err(io::Error::other("mạng chưa qua kiểm định"));
        }
        if old.id() == model.id() {
            return Ok(old);
        }
        write_whole(&self.weights(model.id()), &net.to_bytes())?;
        let details = serde_json::to_vec_pretty(manifest)?;
        write_whole(&self.dir.join(format!("{}.json", model.id())), &details)?;
        // Bản kèm ứng dụng không nằm trong kho, nên không ghi tên nó.
        let previous = self.read(old.id()).map(|old| old.id().to_owned());
        self.point(Some(model.id().to_owned()), previous)?;
        Ok(model)
    }

    /// Bỏ bản hiện tại, dùng lại bản trước, hoặc bản kèm ứng dụng khi không có bản trước.
    pub fn roll_back(&self) -> io::Result<Model> {
        let previous = self.pointer().previous;
        self.point(previous.filter(|id| self.read(id).is_some()), None)?;
        Ok(self.load())
    }

    /// Lý lịch của bản đang dùng. Bản kèm ứng dụng thì không có.
    pub fn manifest(&self) -> Option<Manifest> {
        let bytes = fs::read(self.dir.join(format!("{}.json", self.load().id()))).ok()?;
        serde_json::from_slice(&bytes).ok()
    }

    fn weights(&self, id: &str) -> PathBuf {
        self.dir.join(format!("{id}.net"))
    }

    fn pointer(&self) -> Pointer {
        fs::read(self.dir.join("active.json"))
            .ok()
            .and_then(|bytes| serde_json::from_slice(&bytes).ok())
            .filter(|pointer: &Pointer| {
                pointer.schema == SCHEMA && pointer.bundled == Model::bundled().id()
            })
            .unwrap_or_default()
    }

    fn point(&self, current: Option<String>, previous: Option<String>) -> io::Result<()> {
        let pointer = Pointer {
            schema: SCHEMA,
            current,
            previous,
            bundled: Model::bundled().id().to_owned(),
        };
        write_whole(
            &self.dir.join("active.json"),
            &serde_json::to_vec_pretty(&pointer)?,
        )
    }

    /// Tên là mã băm nội dung, nên tệp hỏng một bit cũng bị phát hiện. Mạng chỉnh cho bản
    /// đánh giá khác thì không dùng được.
    fn read(&self, id: &str) -> Option<Model> {
        let details = fs::read(self.dir.join(format!("{id}.json"))).ok()?;
        let manifest: Manifest = serde_json::from_slice(&details).ok()?;
        let net = Net::from_bytes(&fs::read(self.weights(id)).ok()?).ok()?;
        let model = Model::new(Arc::new(net));
        (model.id() == id && manifest.eval_version == EVAL_VERSION).then_some(model)
    }
}

/// Ghi trọn tệp hoặc không ghi gì: tệp cũ chỉ bị thay sau khi tệp mới đã nằm trên đĩa.
pub(crate) fn write_whole(path: &Path, bytes: &[u8]) -> io::Result<()> {
    let draft = path.with_extension("tmp");
    let mut file = File::create(&draft)?;
    file.write_all(bytes)?;
    file.sync_all()?;
    drop(file);
    fs::rename(&draft, path)?;
    // Windows không cho mở thư mục như tệp và cũng không cần bước này.
    #[cfg(unix)]
    if let Some(dir) = path.parent() {
        File::open(dir)?.sync_all()?;
    }
    Ok(())
}
