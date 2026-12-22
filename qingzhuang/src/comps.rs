use crate::install::{self, Ev, Job};
use crate::model::Paths;
use serde::{Deserialize, Serialize};
use std::sync::mpsc::Sender;

#[derive(Debug, Clone, Deserialize, Serialize)]
pub struct CompFile {
    #[serde(default)]
    pub schema: u32,
    #[serde(default)]
    pub items: Vec<CompItem>,
}

#[derive(Debug, Clone, Deserialize, Serialize)]
pub struct CompItem {
    pub id: String,
    pub name: String,
    #[serde(default)]
    pub desc: String,
    #[serde(default)]
    pub category: String,
    /// appx = 微软商店应用；feature = 可选功能；tool = 修复工具
    #[serde(default)]
    pub kind: String,
    #[serde(default)]
    pub family: String,
    #[serde(default)]
    pub winget: String,
    #[serde(default)]
    pub feature: String,
    #[serde(default)]
    pub program: String,
    #[serde(default)]
    pub args: Vec<String>,
    #[serde(default)]
    pub elevated: bool,
}

pub fn parse(text: &str) -> Vec<CompItem> {
    serde_json::from_str::<CompFile>(text)
        .map(|f| f.items)
        .unwrap_or_default()
}

/// 后台拉一次本机已安装的 Appx 包族名
pub fn spawn_scan(tx: Sender<Ev>) {
    std::thread::spawn(move || {
        let script = "$x=@(Get-AppxPackage -ErrorAction SilentlyContinue | ForEach-Object { $_.PackageFamilyName }); ConvertTo-Json -InputObject $x -Compress";
        let fams = match install::powershell(script) {
            Ok(out) => serde_json::from_str::<serde_json::Value>(out.trim())
                .map(|v| match v {
                    serde_json::Value::Array(a) => a
                        .iter()
                        .filter_map(|x| x.as_str().map(str::to_string))
                        .collect(),
                    serde_json::Value::String(s) => vec![s],
                    _ => Vec::new(),
                })
                .unwrap_or_default(),
            Err(_) => Vec::new(),
        };
        let _ = tx.send(Ev::CompScanDone(fams));
    });
}

/// 恢复 / 启用 / 执行一个组件
pub fn spawn_restore(paths: Paths, it: CompItem, tx: Sender<Ev>) {
    std::thread::spawn(move || {
        let res = match it.kind.as_str() {
            "appx" => restore_appx(&paths, &it),
            "feature" => enable_feature(&paths, &it),
            "tool" => run_tool(&paths, &it),
            _ => Err("未知的组件类型".to_string()),
        };
        let (ok, message) = match res {
            Ok(m) => (true, m),
            Err(e) => (false, e),
        };
        let _ = tx.send(Ev::CompDone {
            id: it.id.clone(),
            ok,
            message,
        });
    });
}

/// 1) 先按包族名就地注册（包文件还在系统里时秒恢复，不需要管理员）
/// 2) 不行再提权试一次：按族名注册 + 到 WindowsApps 里找 AppxManifest.xml 走 -Register（兼容 Win10 老系统）
/// 3) 最后走 winget 的 Microsoft Store id（微软官方商店渠道重新下载）
fn restore_appx(paths: &Paths, it: &CompItem) -> Result<String, String> {
    let fam = it.family.trim();
    if fam.is_empty() {
        return Err("这条组件没有配置包族名".into());
    }
    let fam_q = fam.replace('\'', "''");
    let quick = format!(
        "$ErrorActionPreference='Stop'; Add-AppxPackage -RegisterByFamilyName -MainPackage '{fam_q}' -ErrorAction Stop"
    );
    if let Ok((0, _, _)) = install::powershell_status(&quick) {
        return Ok("已恢复".into());
    }

    // 提权再试：Inbox 包重新注册通常要管理员
    let (pkg_name, pub_id) = fam.split_once('_').unwrap_or_default();
    let elevated_script = format!(
        "$ErrorActionPreference='Stop'; try {{ Add-AppxPackage -RegisterByFamilyName -MainPackage '{fam_q}' -ErrorAction Stop; exit 0 }} catch {{ }}; \
         $d = Get-ChildItem 'C:\\Program Files\\WindowsApps' -Directory -Filter '{pkg_name}_*__{pub_id}' -ErrorAction SilentlyContinue | Sort-Object Name -Descending | Select-Object -First 1; \
         if ($d) {{ Add-AppxPackage -Register (Join-Path $d.FullName 'AppxManifest.xml') -DisableDevelopmentMode -ErrorAction Stop; exit 0 }}; exit 1"
    );
    let job = Job {
        program: "powershell.exe".into(),
        args: vec![
            "-NoProfile".into(),
            "-NonInteractive".into(),
            "-ExecutionPolicy".into(),
            "Bypass".into(),
            "-Command".into(),
            elevated_script,
        ],
        ..Default::default()
    };
    if let Ok(Some(0)) = install::run_elevated_job(paths, &format!("appx-{}", it.id), &job) {
        return Ok("已恢复".into());
    }

    let wg = it.winget.trim();
    if wg.is_empty() {
        return Err("就地注册失败，且没有配置商店 id，请到 Microsoft Store 手动安装".into());
    }
    // winget 对 msstore 源：协议由 --accept 参数自动同意
    let script = format!(
        "$o = & winget install --id {wg} --source msstore --accept-package-agreements --accept-source-agreements --silent --disable-interactivity 2>&1 | Out-String; if ($LASTEXITCODE -eq 0) {{ exit 0 }}; Write-Error $o; exit $LASTEXITCODE"
    );
    match install::powershell_status(&script) {
        Ok((0, _, _)) => Ok("已从微软商店恢复".into()),
        Ok((code, _, err)) => {
            let hint = err.trim();
            if hint.is_empty() {
                Err(format!(
                    "恢复失败（退出码 {code}），可在 Microsoft Store 手动安装"
                ))
            } else {
                Err(format!(
                    "恢复失败：{}",
                    hint.chars().take(120).collect::<String>()
                ))
            }
        }
        Err(e) => Err(e),
    }
}

fn enable_feature(paths: &Paths, it: &CompItem) -> Result<String, String> {
    let job = Job {
        program: "dism.exe".into(),
        args: vec![
            "/online".into(),
            "/enable-feature".into(),
            format!("/featurename:{}", it.feature),
            "/all".into(),
            "/norestart".into(),
        ],
        ..Default::default()
    };
    let code = install::run_elevated_job(paths, &format!("comp-{}", it.id), &job)?;
    match code {
        Some(0) => Ok("已启用".into()),
        Some(3010) => Ok("已启用，需要重启电脑后生效".into()),
        Some(c) => Err(format!("DISM 退出代码 {c}")),
        None => Err("DISM 没有回传结果".into()),
    }
}

fn run_tool(paths: &Paths, it: &CompItem) -> Result<String, String> {
    let job = Job {
        program: it.program.clone(),
        args: it.args.clone(),
        ..Default::default()
    };
    let code = install::run_elevated_job(paths, &format!("tool-{}", it.id), &job)?;
    match code {
        Some(0) => Ok("执行完成".into()),
        Some(3010) => Ok("执行完成，需要重启".into()),
        Some(c) => Err(format!("{} 退出代码 {c}", it.program)),
        None => Err("工具没有回传结果".into()),
    }
}
