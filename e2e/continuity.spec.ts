import {expect,test} from "@playwright/test";
import {installCadrisTauriMock} from "./mockTauri";

test.beforeEach(async({page})=>{
  await installCadrisTauriMock(page);
  await page.setViewportSize({width:960,height:640});
  await page.goto("/");
  await page.evaluate(()=>{
    type Data=Record<string,unknown>;
    const {__TAURI_INTERNALS__:api}=window as unknown as {__TAURI_INTERNALS__:{invoke:(cmd:string,args?:Data)=>Promise<unknown>}};
    const invoke=api.invoke;
    let pending=true;
    api.invoke=async(cmd,args={})=>{
      if(cmd==="handoff_status") return {...await invoke(cmd,args) as Data,wasDirty:true,device:"工作站",closedAt:1700000000,deliveries:1,
        xmp:pending?[{sidecar:"pair.xmp",paths:["pair.jpg","pair.arw"],error:"檔案唯讀",attempted:1700000000}]:[]};
      if(cmd==="sync_xmp_sidecars"){pending=false;document.body.dataset.write=JSON.stringify(args.relativePaths);}
      if(cmd==="list_backup_history")return [{id:"ingest-long-id",created:1700000000,primary:"D:/DCIM",secondary:"E:/DCIM",excluded:1,count:6,verification:"readBack"}];
      if(cmd==="check_backup_copies"){
        const req=args.request as Data;
        const repair=req.source==="replica";
        const done=args.token==="ticket";
        if(done) document.body.dataset.repaired=String(req.role);
        return {rows:[{path:"one.arw",role:"secondary",status:done?"verified":"missing",size:10,from:repair?"D:/DCIM/one.arw":null},
        {path:"two.jpg",role:"secondary",size:5,status:"conflict",problem:"保留現有檔案"}],
        verified:done?2:1,missing:done?0:1,unreadable:0,unchecked:0,conflicts:1,required:10,bytes:10,
        excluded:1,warnings:[],checkedAt:1700000000,repaired:done?1:0,repairable:1,token:repair&&!done?"ticket":""};
      }
      return invoke(cmd,args);
    };
  });
});
test("handoff shows one pending pair and opens without external writes",async({page})=>{
  await page.getByRole("button",{name:"開啟照片資料夾"}).click();
  const dialog=page.getByRole("dialog",{name:"接續圖庫工作"});
  await expect(dialog).toContainText("上次未正常關閉");
  await expect(dialog).toContainText("工作站");
  await expect(dialog).toContainText("2 張照片 · 1 份側車檔");
  await expect(page.locator("body")).not.toHaveAttribute("data-write");
  await dialog.getByText("待辦明細").click();
  await expect(dialog).toContainText("檔案唯讀");
  await dialog.getByRole("button",{name:"重試待辦 XMP"}).click();
  await expect(page.locator("body")).toHaveAttribute("data-write",'["pair.jpg","pair.arw"]');
  await page.getByRole("button",{name:"關閉圖庫並準備交接"}).click();
  await page.getByRole("button",{name:"保留待辦並關閉"}).click();
  await expect(page.getByText(/圖庫已關閉，請用系統安全退出磁碟/).first()).toBeVisible();
});
test("backup history invalidates a plan on target change and repairs only with confirmation",async({page})=>{
  await page.getByRole("tab",{name:"備份"}).click();
  await page.getByRole("button",{name:"歷史批次"}).click();
  const dialog=page.getByRole("dialog",{name:"歷史批次"});
  await dialog.getByLabel("檢查範圍").selectOption("secondary");
  await dialog.getByText("開始唯讀復查").click();
  await expect(dialog).toContainText("內容不同 1");
  await dialog.getByLabel("補缺來源").selectOption("replica");
  await dialog.getByText("預覽補缺計畫").click();
  const confirm=dialog.getByRole("button",{name:/確認只補缺檔/});
  await expect(confirm).toBeEnabled();
  await dialog.getByLabel("檢查範圍").selectOption("primary");
  await expect(confirm).toHaveCount(0);
  await dialog.getByLabel("檢查範圍").selectOption("secondary");
  await dialog.getByText("預覽補缺計畫").click();
  await expect(page.locator("body")).not.toHaveAttribute("data-repaired");
  await page.evaluate(()=>document.documentElement.style.fontSize="125%");
  await expect(confirm).toBeEnabled();
  if(process.env.CADRIS_CAPTURE)await page.screenshot({path:"src-tauri/target/preview19.png",scale:"css"});
  await confirm.focus();
  await page.keyboard.press("Enter");
  await expect(page.locator("body")).toHaveAttribute("data-repaired","secondary");
  await expect(dialog).toContainText("已新增 1 檔");
  await expect(dialog).toContainText("保留現有檔案");
  await page.keyboard.press("Escape");
  await expect(dialog).toHaveCount(0);
});

test("requires acknowledgement for another copy with the same full library identity",async({page})=>{
  await page.evaluate(()=>localStorage.setItem("cadris.mount.library-id", JSON.stringify({mount:"other",revision:3})));
  await page.getByRole("button",{name:"開啟照片資料夾"}).click();
  const dialog=page.getByRole("dialog",{name:"接續圖庫工作"});
  await expect(dialog).toContainText("複製的分支");
  await page.keyboard.press("Escape");
  await expect(dialog).toBeVisible();
  await expect(dialog.getByText("重試待辦 XMP")).toHaveCount(0);
  await dialog.getByText("確認開啟這份圖庫").click();
  await expect(page.locator("body")).not.toHaveAttribute("data-write");
});
