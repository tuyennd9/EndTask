fn main() {
    println!("cargo:rerun-if-changed=assets/icon.ico");
    println!("cargo:rerun-if-changed=build.rs");

    if std::env::var("CARGO_CFG_TARGET_OS").as_deref() != Ok("windows") {
        return;
    }

    let manifest = r#"<?xml version="1.0" encoding="UTF-8" standalone="yes"?>
<assembly xmlns="urn:schemas-microsoft-com:asm.v1" manifestVersion="1.0">
  <assemblyIdentity type="win32" name="EndTask" version="1.0.0.0" processorArchitecture="*"/>
  <description>EndTask</description>
  <trustInfo xmlns="urn:schemas-microsoft-com:asm.v3">
    <security>
      <requestedPrivileges>
        <requestedExecutionLevel level="asInvoker" uiAccess="false"/>
      </requestedPrivileges>
    </security>
  </trustInfo>
  <compatibility xmlns="urn:schemas-microsoft-com:compatibility.v1">
    <application>
      <supportedOS Id="{8e0f7a12-bfb3-4fe8-b9a5-48fd50a15a9a}"/>
      <supportedOS Id="{1f676c76-80e1-4239-95bb-83d0f6d0da78}"/>
    </application>
  </compatibility>
  <application xmlns="urn:schemas-microsoft-com:asm.v3">
    <windowsSettings>
      <dpiAware xmlns="http://schemas.microsoft.com/SMI/2005/WindowsSettings">true/pm</dpiAware>
      <dpiAwareness xmlns="http://schemas.microsoft.com/SMI/2016/WindowsSettings">PerMonitorV2</dpiAwareness>
      <longPathAware xmlns="http://schemas.microsoft.com/SMI/2016/WindowsSettings">true</longPathAware>
    </windowsSettings>
  </application>
</assembly>
"#;

    let mut res = winresource::WindowsResource::new();
    res.set_manifest(manifest);
    res.set_icon("assets/icon.ico");
    res.set("ProductName", "EndTask");
    res.set("FileDescription", "EndTask - Quản lý nhanh ứng dụng");
    res.set("LegalCopyright", "Copyright (c) 2026 EndTask");
    res.set("OriginalFilename", "EndTask.exe");
    res.set("InternalName", "EndTask");
    res.set("CompanyName", "EndTask");
    res.set_version_info(
        winresource::VersionInfo::PRODUCTVERSION,
        0x0001_0000_0000_0000,
    );
    res.set_version_info(winresource::VersionInfo::FILEVERSION, 0x0001_0000_0000_0000);

    res.compile().expect("Không nhúng được tài nguyên Windows");
}
