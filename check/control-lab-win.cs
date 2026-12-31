using System;
using System.Text;
using System.Diagnostics;
using System.ComponentModel;
using System.Runtime.InteropServices;
public static class LabTest {
  const uint Query=8, Duplicate=2, Assign=1, AdjustDefault=0x80, AdjustSession=0x100;
  [DllImport("kernel32.dll")] static extern IntPtr GetCurrentProcess();
  [DllImport("kernel32.dll",SetLastError=true)] static extern IntPtr OpenProcess(uint access,bool inherit,int pid);
  [DllImport("kernel32.dll")] static extern bool CloseHandle(IntPtr h);
  [DllImport("kernel32.dll")] static extern IntPtr LocalFree(IntPtr h);
  [DllImport("advapi32.dll",SetLastError=true)] static extern bool OpenProcessToken(IntPtr p,uint access,out IntPtr t);
  [DllImport("advapi32.dll",SetLastError=true)] static extern bool GetTokenInformation(IntPtr token,int kind,IntPtr buffer,int length,out int needed);
  [DllImport("advapi32.dll",SetLastError=true)] static extern bool DuplicateTokenEx(IntPtr token,uint access,IntPtr attributes,int level,int type,out IntPtr duplicate);
  [DllImport("advapi32.dll",SetLastError=true)] static extern bool CreateRestrictedToken(IntPtr token,uint flags,uint disable,IntPtr groups,uint del,IntPtr privs,uint restrict,IntPtr sids,out IntPtr limited);
  [DllImport("advapi32.dll",SetLastError=true)] static extern bool SetTokenInformation(IntPtr t,int kind,IntPtr p,int length);
  [DllImport("advapi32.dll",CharSet=CharSet.Unicode,SetLastError=true)] static extern bool ConvertStringSidToSidW(string sid,out IntPtr result);
  [DllImport("advapi32.dll")] static extern int GetLengthSid(IntPtr sid);
  [DllImport("advapi32.dll")] static extern IntPtr GetSidSubAuthorityCount(IntPtr sid);
  [DllImport("advapi32.dll")] static extern IntPtr GetSidSubAuthority(IntPtr sid,uint index);
  [StructLayout(LayoutKind.Sequential)] struct Label{public IntPtr Sid;public uint Attr;}
  [StructLayout(LayoutKind.Sequential,CharSet=CharSet.Unicode)] struct Startup{
    public int cb;public string reserved,desktop,title;public uint x,y,xsize,ysize,xcount,ycount,fill,flags;public short show,cbreserved;public IntPtr reserved2,input,output,error;
  }
  [StructLayout(LayoutKind.Sequential)] struct Proc{public IntPtr process,thread;public int pid,tid;}
  [DllImport("advapi32.dll",CharSet=CharSet.Unicode,SetLastError=true)]
  static extern bool CreateProcessAsUserW(IntPtr token,string app,StringBuilder cmd,IntPtr proc,IntPtr thread,bool inherit,uint flags,IntPtr env,string cwd,ref Startup startup,out Proc result);
  [DllImport("advapi32.dll",CharSet=CharSet.Unicode,SetLastError=true)] static extern bool CreateProcessWithTokenW(IntPtr token,uint logonFlags,string app,StringBuilder cmd,uint flags,IntPtr env,string cwd,ref Startup startup,out Proc result);
  static Win32Exception Error(string message){return new Win32Exception(Marshal.GetLastWin32Error(),message);}
  static bool StandardToken(IntPtr t){
    IntPtr buf=Marshal.AllocHGlobal(1024);
    try{
      int n;
      if(!GetTokenInformation(t,20,buf,4,out n)||Marshal.ReadInt32(buf)!=0)return false;
      if(!GetTokenInformation(t,25,buf,1024,out n))return false;
      var sid=Marshal.ReadIntPtr(buf);if(sid==IntPtr.Zero)return false;
      var count=Marshal.ReadByte(GetSidSubAuthorityCount(sid));if(count==0)return false;
      var rid=Marshal.ReadInt32(GetSidSubAuthority(sid,(uint)(count-1)));
      return rid>=0x1000&&rid<=0x2000;
    }finally{Marshal.FreeHGlobal(buf);}
  }
  public static bool StandardProcess(int pid){
    var p=OpenProcess(0x1000,false,pid);if(p==IntPtr.Zero)return false;IntPtr t;
    try{if(!OpenProcessToken(p,Query,out t))return false;try{return StandardToken(t);}finally{CloseHandle(t);}}
    finally{CloseHandle(p);}
  }
  public static int StartStandard(string app,string args){
    IntPtr source,limited=IntPtr.Zero,query;
    if(!OpenProcessToken(GetCurrentProcess(),Query,out query))throw Error("test token query failed");
    bool standard;try{standard=StandardToken(query);}finally{CloseHandle(query);}
    if(standard){var p=Process.Start(new ProcessStartInfo(app,args){UseShellExecute=false});return p.Id;}
    if(!OpenProcessToken(GetCurrentProcess(),Query|Duplicate|Assign|AdjustDefault,out source))throw Error("test limited token open failed");
    try{
      // Lower only this disposable test runner's own token. Never obtain
      // another account's token, elevate, or bypass UAC.
      var linkedBuf=Marshal.AllocHGlobal(IntPtr.Size);
      try{
        int n;
        if(GetTokenInformation(source,19,linkedBuf,IntPtr.Size,out n)){
          var linked=Marshal.ReadIntPtr(linkedBuf);
          if(linked!=IntPtr.Zero){
            try{IntPtr candidate;if(StandardToken(linked)&&DuplicateTokenEx(linked,Query|Duplicate|Assign|AdjustDefault,IntPtr.Zero,2,1,out candidate)){limited=candidate;}}
            finally{CloseHandle(linked);}
          }
        }
      }finally{Marshal.FreeHGlobal(linkedBuf);}
      if(limited==IntPtr.Zero){
      if(!CreateRestrictedToken(source,5,0,IntPtr.Zero,0,IntPtr.Zero,0,IntPtr.Zero,out limited))throw Error("restricted limited test token unavailable");
      IntPtr sid;if(!ConvertStringSidToSidW("S-1-16-8192",out sid))throw Error("medium test SID unavailable");
      try{
        var l=new Label{Sid=sid,Attr=0x20};
        var bytes=Marshal.SizeOf(typeof(Label))+GetLengthSid(sid);
        var mem=Marshal.AllocHGlobal(bytes);
        try{Marshal.StructureToPtr(l,mem,false);if(!SetTokenInformation(limited,25,mem,bytes))throw Error("test medium token downgrade failed");}
        finally{Marshal.FreeHGlobal(mem);}
      }finally{LocalFree(sid);}
      }
      if(!StandardToken(limited))throw new InvalidOperationException("blocked: runner cannot produce a verified medium non-elevated token");
      var startup=new Startup{cb=Marshal.SizeOf(typeof(Startup)),desktop="winsta0\\default"};
      Proc result;
      if(!CreateProcessAsUserW(limited,app,new StringBuilder("\""+app+"\" "+args),IntPtr.Zero,IntPtr.Zero,false,0,IntPtr.Zero,null,ref startup,out result)){
        if(!CreateProcessWithTokenW(limited,0,app,new StringBuilder("\""+app+"\" "+args),0,IntPtr.Zero,null,ref startup,out result))throw Error("verified limited test process launch failed");
      }
      CloseHandle(result.thread);CloseHandle(result.process);return result.pid;
    }finally{if(limited!=IntPtr.Zero)CloseHandle(limited);CloseHandle(source);}
  }
  [StructLayout(LayoutKind.Sequential)]public struct R{public int l,t,r,b;}
  [StructLayout(LayoutKind.Sequential)]public struct P{public int x,y;}
  delegate bool Each(IntPtr w,IntPtr d);
  [DllImport("user32.dll")]static extern bool EnumWindows(Each e,IntPtr d);
  [DllImport("user32.dll")]static extern bool IsWindowVisible(IntPtr w);
  [DllImport("user32.dll",CharSet=CharSet.Unicode)]static extern int GetWindowText(IntPtr w,StringBuilder s,int n);
  [DllImport("user32.dll",CharSet=CharSet.Unicode)]static extern int GetClassName(IntPtr w,StringBuilder s,int n);
  [DllImport("user32.dll")]static extern uint GetWindowThreadProcessId(IntPtr w,out uint p);
  [DllImport("user32.dll")]static extern IntPtr GetDlgItem(IntPtr w,int id);
  [DllImport("user32.dll",CharSet=CharSet.Unicode,SetLastError=true)]static extern IntPtr SendMessageTimeoutW(IntPtr w,uint msg,UIntPtr wp,StringBuilder text,uint flags,uint timeout,out UIntPtr result);
  [DllImport("user32.dll")]public static extern bool GetClientRect(IntPtr w,out R r);
  [DllImport("user32.dll")]public static extern bool ClientToScreen(IntPtr w,ref P p);
  [DllImport("user32.dll")]public static extern bool GetWindowRect(IntPtr w,out R r);
  static string Title(IntPtr w){var b=new StringBuilder(256);GetWindowText(w,b,b.Capacity);return b.ToString();}
  static string Class(IntPtr w){var b=new StringBuilder(256);GetClassName(w,b,b.Capacity);return b.ToString();}
  public static int Pid(IntPtr w){uint p;GetWindowThreadProcessId(w,out p);return (int)p;}
  public static IntPtr Lab(){IntPtr found=IntPtr.Zero;bool multiple=false;EnumWindows((w,d)=>{if(IsWindowVisible(w)&&Class(w)=="VestraSyntheticControlLab-v1"&&Title(w).StartsWith("Vestra synthetic lab [")){if(found!=IntPtr.Zero){multiple=true;return false;}found=w;}return true;},IntPtr.Zero);if(multiple)throw new InvalidOperationException("multiple fixture windows");return found;}
  public static IntPtr BrowserWindow(int pid){IntPtr found=IntPtr.Zero;EnumWindows((w,d)=>{if(IsWindowVisible(w)&&Pid(w)==pid&&Title(w).StartsWith("Vestra synthetic browser lab:")){found=w;return false;}return true;},IntPtr.Zero);return found;}
  public static IntPtr Preview(int pid){IntPtr found=IntPtr.Zero;EnumWindows((w,d)=>{if(IsWindowVisible(w)&&Pid(w)==pid&&Title(w)=="Synthetic lab screenshot (local only)")found=w;return true;},IntPtr.Zero);return found;}
  public static string LabText(IntPtr w,int id){
    if(w==IntPtr.Zero||Class(w)!="VestraSyntheticControlLab-v1")throw new InvalidOperationException("not exact synthetic fixture");
    var child=GetDlgItem(w,id);if(child==IntPtr.Zero||Pid(child)!=Pid(w))throw new InvalidOperationException("not fixture control");
    var text=new StringBuilder(256);UIntPtr result;
    if(SendMessageTimeoutW(child,0xd,new UIntPtr((uint)text.Capacity),text,2,100,out result)==IntPtr.Zero)throw Error("fixture read failed");
    return text.ToString();
  }
}
