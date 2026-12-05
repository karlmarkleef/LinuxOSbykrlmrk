$vmrun = "C:\Program Files\VMware\VMware Workstation\vmrun.exe"
$vmx = "H:\LinuxOSbykrlmrk\MAI\VMs\marklinux-uefi-test\marklinux-uefi-test.vmx"

Write-Host "Starting VM with fresh config..."
$output = & $vmrun start $vmx nogui 2>&1
Write-Host $output

Start-Sleep -Seconds 30

Write-Host ""
Write-Host "=== VM List ==="
& $vmrun list

Write-Host ""
Write-Host "=== VMware Log (last 60 lines) ==="
Get-Content "H:\LinuxOSbykrlmrk\MAI\VMs\marklinux-uefi-test\vmware.log" -Tail 60
