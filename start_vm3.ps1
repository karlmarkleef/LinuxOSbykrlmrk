$vmrun = "C:\Program Files\VMware\VMware Workstation\vmrun.exe"
$vmx = "H:\LinuxOSbykrlmrk\MAI\VMs\marklinux-uefi-test\marklinux-uefi-test.vmx"

Write-Host "Starting VM with updated config..."
& $vmrun start $vmx nogui 2>&1
Start-Sleep -Seconds 30

Write-Host "=== VM List ==="
& $vmrun list 2>&1

Write-Host ""
Write-Host "=== VMware Log (last 100 lines) ==="
Get-Content "H:\LinuxOSbykrlmrk\MAI\VMs\marklinux-uefi-test\vmware.log" -Tail 100
