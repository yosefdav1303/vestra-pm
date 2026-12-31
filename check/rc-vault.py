"""Synthetic Windows CI fixture only. Never reads or changes a pre-existing credential."""
import ctypes as c, ctypes.wintypes as w, os,sys
assert os.environ.get('GITHUB_ACTIONS')=='true'
TARGET='github.Vestra PM connectors';SECRET='RC_SYNTHETIC_VAULT_MARKER_0_12_0_NOT_REAL'
class Credential(c.Structure):
    _fields_=[('Flags',w.DWORD),('Type',w.DWORD),('TargetName',w.LPWSTR),('Comment',w.LPWSTR),('LastWritten',w.FILETIME),('CredentialBlobSize',w.DWORD),('CredentialBlob',c.POINTER(c.c_ubyte)),('Persist',w.DWORD),('AttributeCount',w.DWORD),('Attributes',w.LPVOID),('TargetAlias',w.LPWSTR),('UserName',w.LPWSTR)]
dll=c.WinDLL('Advapi32.dll',use_last_error=True)
dll.CredReadW.argtypes=[w.LPCWSTR,w.DWORD,w.DWORD,c.POINTER(c.POINTER(Credential))]
dll.CredWriteW.argtypes=[c.POINTER(Credential),w.DWORD]
dll.CredDeleteW.argtypes=[w.LPCWSTR,w.DWORD,w.DWORD]
dll.CredFree.argtypes=[w.LPVOID]
raw=SECRET.encode('utf-16le')
def read():
    ptr=c.POINTER(Credential)()
    if not dll.CredReadW(TARGET,1,0,c.byref(ptr)):
        assert c.get_last_error()==1168,'Credential read error'
        return None
    try:return c.string_at(ptr.contents.CredentialBlob,ptr.contents.CredentialBlobSize)
    finally:dll.CredFree(ptr)
phase=sys.argv[1]
if phase=='seed':
    assert read() is None,'Existing credential; refusing to touch'
    b=(c.c_ubyte*len(raw)).from_buffer_copy(raw)
    v=Credential(Type=1,TargetName=TARGET,CredentialBlobSize=len(raw),CredentialBlob=b,Persist=3,UserName='Synthetic RC QA')
    assert dll.CredWriteW(c.byref(v),0),'Credential write failed'
    assert read()==raw
elif phase=='check':assert read()==raw,'Windows secure credential missing or changed'
elif phase=='cleanup':
    val=read()
    if val is not None:
        assert val==raw,'Non-fixture credential; refusing delete'
        assert dll.CredDeleteW(TARGET,1,0)
else:raise AssertionError(phase)
print('PASS synthetic Windows Credential Manager',phase)
