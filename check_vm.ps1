$vmrun = "C:\Program Files\VMware\VMware Workstation\vmrun.exe"
$vmx = "H:\LinuxOSbykrlmrk\MAI\VMs\marklinux-uefi-test\marklinux-uefi-test.vmx"

Write-Host "=== VM List ==="
& $vmrun list

Write-Host ""
Write-Host "=== Taking Screenshot ==="
& $vmrun captureScreen $vmx "H:\LinuxOSbykrlmrk\MAI\VMs\marklinux-uefi-test\screenshot-boot.png" 0

Write-Host ""
Write-Host "=== VMware Log (tail) ==="
Get-Content "H:\LinuxOSbykrlmrk\MAI\VMs\marklinux-uefi-test\vmware.log" -Tail 100
